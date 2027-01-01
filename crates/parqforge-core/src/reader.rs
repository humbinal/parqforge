//! Shared Parquet reader, batch API and row-group selection.
use arrow::{datatypes::SchemaRef, record_batch::RecordBatch};
use parquet::arrow::arrow_reader::{ParquetRecordBatchReader, ParquetRecordBatchReaderBuilder};
use parquet::errors::{ParquetError, Result as ParquetResult};
use std::{fs::File, path::Path};

use crate::source::DataSource;
use crate::{Error, Result};

mod alignment;
mod projection;
mod scan;

pub(crate) use alignment::column_order;
pub use scan::{Scan, ScanBatch};

const BATCH_SIZE: usize = 8192;
type FileReader = ParquetRecordBatchReaderBuilder<File>;

/// 一次读取的结果：统一 schema + 若干 RecordBatch。
pub struct Batch {
    pub schema: SchemaRef,
    pub batches: Vec<RecordBatch>,
}

impl Batch {
    pub fn num_rows(&self) -> usize {
        self.batches.iter().map(|b| b.num_rows()).sum()
    }

    pub fn column_names(&self) -> Vec<String> {
        self.schema
            .fields()
            .iter()
            .map(|f| f.name().clone())
            .collect()
    }
}

pub(crate) fn open_builder(path: &Path) -> Result<FileReader> {
    let file = File::open(path).map_err(|e| Error::Io {
        path: path.to_path_buf(),
        source: e,
    })?;
    ParquetRecordBatchReaderBuilder::try_new(file).map_err(|source| parquet_error(path, source))
}

// ---------- 单文件 ----------

fn parquet_error(path: &Path, source: ParquetError) -> Error {
    Error::Parquet {
        path: path.to_path_buf(),
        source,
    }
}

fn head_file(
    builder: FileReader,
    n: usize,
    mut offset: usize,
) -> ParquetResult<ParquetRecordBatchReader> {
    let mut first_group = 0;
    let meta = builder.metadata();
    while offset > 0 && first_group < meta.num_row_groups() {
        let rows = meta.row_group(first_group).num_rows().max(0) as usize;
        if offset < rows {
            break;
        }
        offset -= rows;
        first_group += 1;
    }
    let builder = if first_group == 0 {
        builder
    } else {
        let groups = (first_group..meta.num_row_groups()).collect();
        builder.with_row_groups(groups)
    };
    // LIMIT 下推：读到 n 行即停，不解码整文件。
    builder
        .with_batch_size(BATCH_SIZE)
        .with_offset(offset)
        .with_limit(n)
        .build()
}

fn tail_file(builder: FileReader, n: usize) -> ParquetResult<ParquetRecordBatchReader> {
    let meta = builder.metadata();
    // 从尾部挑选恰好覆盖 n 行的 row group，只解码这些，避免全量入内存。
    let mut groups = Vec::new();
    let mut rows_in_selected = 0usize;
    for i in (0..meta.num_row_groups()).rev() {
        groups.push(i);
        rows_in_selected += meta.row_group(i).num_rows().max(0) as usize;
        if rows_in_selected >= n {
            break;
        }
    }
    groups.reverse();
    let offset = rows_in_selected.saturating_sub(n);

    builder
        .with_row_groups(groups)
        .with_batch_size(BATCH_SIZE)
        .with_offset(offset)
        .with_limit(n)
        .build()
}

pub(crate) fn count_file(path: &Path) -> Result<usize> {
    Ok(file_rows(&open_builder(path)?))
}

fn file_rows(builder: &FileReader) -> usize {
    builder.metadata().file_metadata().num_rows().max(0) as usize
}

fn dataset_schema_error(path: &Path, reason: String) -> Error {
    Error::DatasetSchema {
        path: path.to_path_buf(),
        reason,
    }
}

// ---------- 公开 API ----------

pub fn row_count(src: &DataSource) -> Result<usize> {
    match src {
        DataSource::File(p) => count_file(p),
        DataSource::Dataset(ds) => {
            let mut total = 0;
            for f in &ds.files {
                total += count_file(&f.path)?;
            }
            Ok(total)
        }
    }
}

pub fn read_head(src: &DataSource, n: usize) -> Result<Batch> {
    read_head_with(src, n, 0, &[])
}

pub fn read_tail(src: &DataSource, n: usize) -> Result<Batch> {
    read_tail_with(src, n, &[])
}

/// Preview at a zero-based offset, optionally selecting columns in the requested order.
pub fn read_head_with(
    src: &DataSource,
    n: usize,
    offset: usize,
    columns: &[String],
) -> Result<Batch> {
    Scan::new(src, columns)?.head(n, offset)
}

/// Preview the last rows, optionally selecting columns in the requested order.
pub fn read_tail_with(src: &DataSource, n: usize, columns: &[String]) -> Result<Batch> {
    Scan::new(src, columns)?.tail(n)
}
