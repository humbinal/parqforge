//! Reads Parquet previews and projects dataset files into a partition tree.
use super::table::StringTable;
use parqforge_core as core;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
pub(super) const PAGE_ROWS: usize = 100_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    All,
    File(usize),
    Partition(usize),
}

#[derive(Default)]
pub(super) struct Catalog {
    pub(super) files: Vec<SidebarFile>,
    pub(super) partitions: Vec<Partition>,
}

pub(super) struct Partition {
    pub(super) rel: String,
    members: Vec<usize>,
}

impl Catalog {
    pub(super) fn relative_path(&self, target: Target) -> Option<&str> {
        match target {
            Target::All => None,
            Target::File(i) => Some(&self.files[i].rel),
            Target::Partition(i) => Some(&self.partitions[i].rel),
        }
    }

    pub(super) fn source(&self, root: &Path, target: Target) -> core::DataSource {
        let member = |file: &SidebarFile| core::PartitionedFile {
            path: file.path.clone(),
            partition_values: file.values.clone(),
        };
        let files = match target {
            Target::File(i) => return core::DataSource::File(self.files[i].path.clone()),
            Target::All => self.files.iter().map(member).collect(),
            Target::Partition(i) => self.partitions[i]
                .members
                .iter()
                .map(|&i| member(&self.files[i]))
                .collect(),
        };
        let partition_cols = self.files[0]
            .values
            .iter()
            .map(|(k, _)| k.clone())
            .collect();
        core::DataSource::Dataset(core::Dataset {
            root: root.to_owned(),
            partition_cols,
            files,
        })
    }
}

/// Reuse the selected scope and its footer summary while navigating pages.
pub(super) struct Pages {
    pub(super) source: core::DataSource,
    pub(super) info: core::SchemaInfo,
    pub(super) size: u64,
}

pub(super) struct Preview {
    pub(super) data: StringTable,
    pub(super) pages: Arc<Pages>,
}

impl Pages {
    pub(super) fn open(source: core::DataSource) -> core::Result<Preview> {
        let info = core::schema_info(&source)?;
        let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        let size = match &source {
            core::DataSource::File(p) => size(p),
            core::DataSource::Dataset(ds) => ds.files.iter().map(|f| size(&f.path)).sum(),
        };
        Arc::new(Self { source, info, size }).read(1)
    }

    pub(super) fn read(self: Arc<Self>, page: usize) -> core::Result<Preview> {
        let batch = core::read_head_with(&self.source, PAGE_ROWS, (page - 1) * PAGE_ROWS, &[])?;
        let data = StringTable::from_batch(batch, &self.info.columns)?;
        Ok(Preview { data, pages: self })
    }
}

/// 分区下的一个文件。
pub(super) struct SidebarFile {
    pub(super) values: Vec<(String, String)>,
    /// 绝对路径。
    pub(super) path: PathBuf,
    /// 相对分区目录的展示名（已去掉 k=v 分区段），如 `00/xxx.parquet`。
    pub(super) label: String,
    /// 相对数据集根目录的完整路径（含 k=v），用于路径条面包屑。
    pub(super) rel: String,
}

/// 分区树节点：一层 `k=v` 分区。
pub(super) struct PartitionNode {
    /// 折叠状态用的唯一 id。
    pub(super) id: usize,
    /// 该层分区标签，如 `date=2026-07-12` 或 `region=us`。
    pub(super) label: String,
    /// 子树内文件数。
    pub(super) count: usize,
    pub(super) children: Vec<TreeItem>,
}

/// 侧栏树的一项：分区节点或叶子文件。
pub(super) enum TreeItem {
    Node(PartitionNode),
    File(usize),
}

fn build_tree(ds: &core::Dataset) -> (Vec<TreeItem>, Catalog) {
    let mut root: Vec<TreeItem> = Vec::new();
    let mut partitions: Vec<Partition> = Vec::new();
    let mut files = Vec::with_capacity(ds.files.len());
    // Index siblings by parent and label instead of scanning every preceding partition.
    let mut positions = std::collections::HashMap::new();
    for (index, f) in ds.files.iter().enumerate() {
        let flabel = within_partition_label(&ds.root, &f.path);
        let rel = f
            .path
            .strip_prefix(&ds.root)
            .unwrap_or(&f.path)
            .to_string_lossy()
            .into_owned();

        // 沿分区层级下探，逐层查找/创建节点。
        let mut children = &mut root;
        let mut parent: Option<usize> = None;
        for (k, v) in &f.partition_values {
            let label = format!("{k}={v}");
            let pos = *positions.entry((parent, label.clone())).or_insert_with(|| {
                let pos = children.len();
                let node_id = partitions.len();
                let rel = parent
                    .map(|id| {
                        format!(
                            "{}{}{}",
                            partitions[id].rel,
                            std::path::MAIN_SEPARATOR,
                            label
                        )
                    })
                    .unwrap_or_else(|| label.clone());
                partitions.push(Partition {
                    rel,
                    members: Vec::new(),
                });
                children.push(TreeItem::Node(PartitionNode {
                    id: node_id,
                    label,
                    count: 0,
                    children: Vec::new(),
                }));

                pos
            });
            let TreeItem::Node(node) = &mut children[pos] else {
                unreachable!()
            };
            partitions[node.id].members.push(index);
            node.count += 1;
            parent = Some(node.id);
            children = &mut node.children;
        }
        children.push(TreeItem::File(index));
        files.push(SidebarFile {
            values: f.partition_values.clone(),
            path: f.path.clone(),
            label: flabel,
            rel,
        });
    }
    (root, Catalog { files, partitions })
}

/// 文件相对分区目录的路径（去掉所有 `k=v` 目录段，保留其余子路径与文件名）。
fn within_partition_label(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components()
        .filter_map(|c| match c {
            std::path::Component::Normal(os) => {
                let s = os.to_string_lossy();
                if s.contains('=') {
                    None
                } else {
                    Some(s.into_owned())
                }
            }
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}
#[derive(Default)]
pub(super) struct Navigation {
    pub(super) tree: Vec<TreeItem>,
    pub(super) catalog: Arc<Catalog>,
    pub(super) current: Option<Target>,
}

pub(super) fn load_open(path: &Path) -> (Navigation, core::Result<Preview>) {
    match core::open(path) {
        Ok(core::DataSource::Dataset(ds)) => {
            let (tree, catalog) = build_tree(&ds);
            // build_tree 按文件顺序逐层创建节点，首个文件就是第一条分支的首个叶子。
            let current = Target::File(0);
            let result = Pages::open(catalog.source(path, current));
            (
                Navigation {
                    tree,
                    catalog: Arc::new(catalog),
                    current: Some(current),
                },
                result,
            )
        }
        Ok(src) => (Navigation::default(), Pages::open(src)),
        Err(error) => (Navigation::default(), Err(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partition_index_keeps_first_seen_order_and_scopes_equal_labels_to_parents() {
        let root = PathBuf::from("events");
        let files = ["a", "b", "a"]
            .into_iter()
            .enumerate()
            .map(|(i, day)| core::PartitionedFile {
                path: root.join(format!("day={day}/region=eu/{i}.parquet")),
                partition_values: vec![("day".into(), day.into()), ("region".into(), "eu".into())],
            })
            .collect();
        let (tree, Catalog { files, partitions }) = build_tree(&core::Dataset {
            root,
            files,
            partition_cols: vec!["day".into(), "region".into()],
        });
        assert_eq!(partitions.len(), 4);
        assert_eq!(tree.len(), 2);
        for (item, expected) in tree.iter().zip([vec![0, 2], vec![1]]) {
            let TreeItem::Node(parent) = item else {
                panic!()
            };
            assert_eq!(parent.count, expected.len());
            let [TreeItem::Node(region)] = parent.children.as_slice() else {
                panic!()
            };
            assert_eq!(region.count, expected.len());
            assert_eq!(region.children.len(), expected.len());
            for (entry, index) in region.children.iter().zip(expected) {
                let TreeItem::File(id) = entry else { panic!() };
                assert_eq!(*id, index);
                assert_eq!(files[*id].label, format!("{index}.parquet"));
            }
        }
    }

    #[test]
    fn flat_directory_opens_first_file_and_can_preview_all() {
        use arrow::{
            array::{ArrayRef, Int64Array},
            record_batch::RecordBatch,
        };
        use parquet::arrow::ArrowWriter;
        let dir = tempfile::tempdir().unwrap();
        for id in [1, 2] {
            let batch = RecordBatch::try_from_iter([(
                "id",
                Arc::new(Int64Array::from(vec![id])) as ArrayRef,
            )])
            .unwrap();
            let file = std::fs::File::create(dir.path().join(format!("{id}.parquet"))).unwrap();
            let mut writer = ArrowWriter::try_new(file, batch.schema(), None).unwrap();
            writer.write(&batch).unwrap();
            writer.close().unwrap();
        }
        let (nav, preview) = load_open(dir.path());
        assert_eq!(nav.current, Some(Target::File(0)));
        assert_eq!(preview.unwrap().data.row_count(), 1);
        let all = Pages::open(nav.catalog.source(dir.path(), Target::All)).unwrap();
        assert_eq!(all.data.row_count(), 2);
        assert_eq!(all.pages.info.num_files, 2);
        assert!(all.pages.info.partition_cols.is_empty());
    }

    #[test]
    fn paging_across_files_keeps_partition_values_and_totals() {
        use arrow::{
            array::{ArrayRef, Int64Array},
            record_batch::RecordBatch,
        };
        use parquet::arrow::ArrowWriter;
        let dir = tempfile::tempdir().unwrap();
        for (name, range) in [("a", 0..PAGE_ROWS - 1), ("b", PAGE_ROWS - 1..PAGE_ROWS + 2)] {
            let path = dir.path().join(format!("day=0/region={name}"));
            std::fs::create_dir_all(&path).unwrap();
            let file = std::fs::File::create(path.join("part.parquet")).unwrap();
            let ids = Int64Array::from_iter_values(range.map(|i| i as i64));
            let batch = RecordBatch::try_from_iter([("id", Arc::new(ids) as ArrayRef)]).unwrap();
            let mut writer = ArrowWriter::try_new(file, batch.schema(), None).unwrap();
            writer.write(&batch).unwrap();
            writer.close().unwrap();
        }
        let core::DataSource::Dataset(ds) = core::open(dir.path()).unwrap() else {
            panic!()
        };
        let (_, catalog) = build_tree(&ds);
        let first = Pages::open(catalog.source(dir.path(), Target::Partition(0))).unwrap();
        assert_eq!(first.pages.info.num_rows, PAGE_ROWS + 2);
        assert_eq!(first.pages.info.num_files, 2);
        assert_eq!(first.data.row_count(), PAGE_ROWS);
        assert_eq!(first.data.cells.rows[PAGE_ROWS - 1][3], "b");
        let last = first.pages.read(2).unwrap();
        assert_eq!(last.data.row_count(), 2);
        assert_eq!(last.data.cells.rows[0][1], PAGE_ROWS.to_string());
        assert_eq!(last.data.cells.rows[1][3], "b");
    }

    #[test]
    #[ignore = "manual high-cardinality partition timing"]
    fn partition_index_large_directory() {
        let root = PathBuf::from("events");
        let files = (0..50_000)
            .map(|index| core::PartitionedFile {
                path: root.join(format!("id={index}/part.parquet")),
                partition_values: vec![("id".into(), index.to_string())],
            })
            .collect();
        let ds = core::Dataset {
            root,
            files,
            partition_cols: vec!["id".into()],
        };
        let start = std::time::Instant::now();
        let (tree, Catalog { files, partitions }) = build_tree(&ds);
        let nodes = partitions.len();
        eprintln!("Built {nodes} partitions in {:?}", start.elapsed());
        assert_eq!((tree.len(), nodes, files.len()), (50_000, 50_000, 50_000));
    }
}
