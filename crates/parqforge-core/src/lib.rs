//! parqforge-core：读取与预览 Parquet 文件及 Hive 分区数据集的核心库。
//!
//! 无 UI 依赖，供 CLI（`pqx`）与 GUI（`ParqForge`）共用。
//! 分区目录发现遵循 pyarrow.dataset / pandas 的 Hive 约定（`key=value/` 目录）。

mod error;
mod format;
mod reader;
mod schema;
mod source;

pub use error::{Error, Result};
pub use format::batches_to_rows;
pub use reader::{Batch, read_head, read_tail, row_count};
pub use schema::{ColumnInfo, SchemaInfo, schema_info};
pub use source::{DataSource, Dataset, PartitionedFile, open};
