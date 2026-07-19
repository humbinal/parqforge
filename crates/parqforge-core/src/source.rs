use std::path::{Path, PathBuf};

use crate::{Error, Result};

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
    let meta = std::fs::metadata(path).map_err(|_| Error::NotFound(path.to_path_buf()))?;
    if meta.is_file() {
        Ok(DataSource::File(path.to_path_buf()))
    } else if meta.is_dir() {
        Ok(DataSource::Dataset(discover(path)?))
    } else {
        Err(Error::NotFound(path.to_path_buf()))
    }
}

/// 递归发现目录下的 parquet 文件，并从路径段解析 Hive 分区键。
fn discover(root: &Path) -> Result<Dataset> {
    let mut parquet_files = Vec::new();
    walk(root, &mut parquet_files)?;
    parquet_files.sort();
    if parquet_files.is_empty() {
        return Err(Error::EmptyDataset(root.to_path_buf()));
    }

    let mut files = Vec::with_capacity(parquet_files.len());
    let mut cols: Option<Vec<String>> = None;

    for path in parquet_files {
        let rel = path.strip_prefix(root).unwrap_or(path.as_path());
        let mut kvs = Vec::new();
        if let Some(parent) = rel.parent() {
            for comp in parent.components() {
                if let std::path::Component::Normal(os) = comp
                    && let Some((k, v)) = os.to_str().and_then(|s| s.split_once('='))
                {
                    kvs.push((k.to_string(), v.to_string()));
                }
            }
        }

        // 所有叶子文件的分区键集合必须一致，否则不是合法的分区数据集。
        let keys: Vec<String> = kvs.iter().map(|(k, _)| k.clone()).collect();
        match &cols {
            None => cols = Some(keys),
            Some(existing) if *existing != keys => {
                return Err(Error::InconsistentPartitioning(format!(
                    "expected partition keys {existing:?}, found {keys:?} at {}",
                    path.display()
                )));
            }
            _ => {}
        }

        files.push(PartitionedFile {
            path,
            partition_values: kvs,
        });
    }

    Ok(Dataset {
        root: root.to_path_buf(),
        partition_cols: cols.unwrap_or_default(),
        files,
    })
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let entries = std::fs::read_dir(dir).map_err(|e| Error::Io {
        path: dir.to_path_buf(),
        source: e,
    })?;
    for entry in entries {
        let entry = entry.map_err(|e| Error::Io {
            path: dir.to_path_buf(),
            source: e,
        })?;
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("parquet") {
            out.push(path);
        }
    }
    Ok(())
}
