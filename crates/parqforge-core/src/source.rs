use std::{
    collections::VecDeque,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use crate::{Error, Result};

mod preview;
pub use preview::open_preview;

/// 数据来源：单个 Parquet 文件，或一个分区数据集目录。
pub enum DataSource {
    File(PathBuf),
    Dataset(Dataset),
}

/// 一个符合 Hive 分区约定的数据集（`.../key=value/.../part.parquet`）。
pub struct Dataset {
    pub root: PathBuf,
    /// 按目录层级顺序识别出的分区列名。
    pub partition_cols: Vec<String>,
    pub files: Vec<PartitionedFile>,
}

/// 数据集中的单个文件及其分区取值。
pub struct PartitionedFile {
    pub path: PathBuf,
    /// 与 `Dataset::partition_cols` 同序的 `(key, value)`。
    pub partition_values: Vec<(String, String)>,
}

/// 打开一个路径：文件 → [`DataSource::File`]；目录 → 发现分区数据集。
pub fn open(path: impl AsRef<Path>) -> Result<DataSource> {
    let path = path.as_ref();
    let meta = source_metadata(path)?;
    if meta.is_file() {
        Ok(DataSource::File(path.to_path_buf()))
    } else if meta.is_dir() {
        Ok(DataSource::Dataset(discover(path)?))
    } else {
        Err(Error::NotFound(path.to_path_buf()))
    }
}

pub(crate) fn source_metadata(path: &Path) -> Result<std::fs::Metadata> {
    std::fs::metadata(path).map_err(|source| {
        if source.kind() == ErrorKind::NotFound {
            Error::NotFound(path.to_path_buf())
        } else {
            Error::Io {
                path: path.to_path_buf(),
                source,
            }
        }
    })
}

/// List candidate paths only, even if they belong to unrelated datasets.
pub fn parquet_paths(root: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    if source_metadata(root)?.is_file() {
        if is_parquet(root) {
            paths.push(root.to_owned());
        }
    } else {
        walk(root, |path| {
            paths.push(path);
            Ok(())
        })?;
    }
    if paths.is_empty() {
        return Err(Error::EmptyDataset(root.to_owned()));
    }
    paths.sort_unstable();
    Ok(paths)
}

fn is_parquet(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("parquet"))
}

/// 递归发现目录下的 parquet 文件，并从路径段解析 Hive 分区键。
fn discover(root: &Path) -> Result<Dataset> {
    let files = discover_files(root, |_| Ok(()))?;
    dataset(root, files)
}

fn dataset(root: &Path, files: Vec<PartitionedFile>) -> Result<Dataset> {
    // Files are already in path order. Copy the partition names once per dataset.
    let columns = files.first().map(partition_keys).unwrap_or_default();
    for file in files.iter().skip(1) {
        if !file
            .partition_values
            .iter()
            .map(|(key, _)| key)
            .eq(&columns)
        {
            return Err(Error::InconsistentPartitioning(format!(
                "expected partition keys {columns:?}, found {:?} at {}",
                partition_keys(file),
                file.path.display()
            )));
        }
    }
    Ok(Dataset {
        root: root.to_path_buf(),
        partition_cols: columns,
        files,
    })
}

pub(crate) fn partition_keys(file: &PartitionedFile) -> Vec<String> {
    file.partition_values
        .iter()
        .map(|(key, _)| key.clone())
        .collect()
}

pub(crate) fn discover_files(
    root: &Path,
    mut validate: impl FnMut(&PartitionedFile) -> Result<()>,
) -> Result<Vec<PartitionedFile>> {
    let mut files = Vec::new();
    walk(root, |path| {
        let file = partitioned_file(root, path);
        validate(&file)?;
        files.push(file);
        Ok(())
    })?;
    if files.is_empty() {
        return Err(Error::EmptyDataset(root.to_owned()));
    }
    files.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

fn partitioned_file(root: &Path, path: PathBuf) -> PartitionedFile {
    let relative = path.strip_prefix(root).unwrap_or(&path);
    let partition_values = relative
        .parent()
        .into_iter()
        .flat_map(Path::components)
        .filter_map(|component| match component {
            std::path::Component::Normal(name) => name.to_str()?.split_once('='),
            _ => None,
        })
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect();
    PartitionedFile {
        path,
        partition_values,
    }
}

// Prefer the type supplied by read_dir. Follow directory links and junctions
// as before, and fall back to metadata when the type is unavailable.
fn entry_path(
    dir: &Path,
    entry: std::io::Result<std::fs::DirEntry>,
) -> Result<Option<(PathBuf, bool)>> {
    let entry = entry.map_err(|source| Error::Io {
        path: dir.to_owned(),
        source,
    })?;
    let path = entry.path();
    let is_dir = match entry.file_type() {
        Ok(kind) if kind.is_dir() => true,
        Ok(kind) if kind.is_file() => false,
        _ => path.is_dir(),
    };
    Ok((is_dir || is_parquet(&path)).then_some((path, is_dir)))
}

fn entries(dir: &Path) -> Result<std::fs::ReadDir> {
    std::fs::read_dir(dir).map_err(|source| Error::Io {
        path: dir.to_owned(),
        source,
    })
}

// Descend to a real file, then give older branches (especially the root)
// another turn before exhausting a large subtree. Bound extra open cursors.
fn walk(root: &Path, mut visit: impl FnMut(PathBuf) -> Result<()>) -> Result<()> {
    const MAX_DEFERRED: usize = 32;
    let mut pending = VecDeque::from([(root.to_owned(), entries(root)?)]);
    while !pending.is_empty() {
        // Fall back to depth-first traversal at the limit.
        let (mut dir, mut cursor) = if pending.len() >= MAX_DEFERRED {
            pending.pop_back()
        } else {
            pending.pop_front()
        }
        .unwrap();
        while let Some(entry) = cursor.next() {
            let Some((path, is_dir)) = entry_path(&dir, entry)? else {
                continue;
            };
            if is_dir {
                pending.push_back((dir, cursor));
                cursor = entries(&path)?;
                dir = path;
            } else {
                visit(path)?;
                if pending.len() >= MAX_DEFERRED {
                    continue;
                }
                pending.push_back((dir, cursor));
                break;
            }
        }
    }
    Ok(())
}
