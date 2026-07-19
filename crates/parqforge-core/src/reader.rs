use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use arrow::array::{ArrayRef, StringArray};
use arrow::compute::concat_batches;
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use arrow::record_batch::RecordBatch;
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

use crate::source::{DataSource, Dataset};
use crate::{Error, Result};

const BATCH_SIZE: usize = 8192;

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

fn open_builder(path: &Path) -> Result<ParquetRecordBatchReaderBuilder<File>> {
    let file = File::open(path).map_err(|e| Error::Io {
        path: path.to_path_buf(),
        source: e,
    })?;
    Ok(ParquetRecordBatchReaderBuilder::try_new(file)?)
}

// ---------- 单文件 ----------

fn head_file(path: &Path, n: usize) -> Result<(SchemaRef, Vec<RecordBatch>)> {
    let builder = open_builder(path)?;
    let schema = builder.schema().clone();
    if n == 0 {
        return Ok((schema, vec![]));
    }
    // LIMIT 下推：读到 n 行即停，不解码整文件。
    let reader = builder.with_batch_size(BATCH_SIZE).with_limit(n).build()?;
    let batches = reader.collect::<std::result::Result<Vec<_>, _>>()?;
    Ok((schema, batches))
}

fn tail_file(path: &Path, n: usize) -> Result<(SchemaRef, Vec<RecordBatch>)> {
    let builder = open_builder(path)?;
    let schema = builder.schema().clone();
    let meta = builder.metadata().clone();
    let total = meta.file_metadata().num_rows().max(0) as usize;
    if n == 0 || total == 0 {
        return Ok((schema, vec![]));
    }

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

    let reader = builder
        .with_row_groups(groups)
        .with_batch_size(BATCH_SIZE)
        .with_offset(offset)
        .with_limit(n)
        .build()?;
    let batches = reader.collect::<std::result::Result<Vec<_>, _>>()?;
    Ok((schema, batches))
}

fn count_file(path: &Path) -> Result<usize> {
    let builder = open_builder(path)?;
    Ok(builder.metadata().file_metadata().num_rows().max(0) as usize)
}

fn data_schema(path: &Path) -> Result<SchemaRef> {
    Ok(open_builder(path)?.schema().clone())
}

// ---------- 分区列拼接 ----------

/// 数据 schema 之后追加分区列；分区值当前统一作为 Utf8 列处理。
fn full_schema(data: &SchemaRef, partition_cols: &[String]) -> SchemaRef {
    let mut fields: Vec<Field> = data.fields().iter().map(|f| f.as_ref().clone()).collect();
    for c in partition_cols {
        fields.push(Field::new(c, DataType::Utf8, true));
    }
    Arc::new(Schema::new(fields))
}

/// 给一个 batch 追加常量分区列，回填到统一 schema。
fn append_partitions(
    batch: &RecordBatch,
    pvals: &[(String, String)],
    full: &SchemaRef,
) -> Result<RecordBatch> {
    let mut cols: Vec<ArrayRef> = batch.columns().to_vec();
    for (_k, v) in pvals {
        let arr = StringArray::from(vec![v.as_str(); batch.num_rows()]);
        cols.push(Arc::new(arr) as ArrayRef);
    }
    Ok(RecordBatch::try_new(full.clone(), cols)?)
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
    match src {
        DataSource::File(p) => {
            let (schema, batches) = head_file(p, n)?;
            Ok(Batch { schema, batches })
        }
        DataSource::Dataset(ds) => head_dataset(ds, n),
    }
}

pub fn read_tail(src: &DataSource, n: usize) -> Result<Batch> {
    match src {
        DataSource::File(p) => {
            let (schema, batches) = tail_file(p, n)?;
            Ok(Batch { schema, batches })
        }
        DataSource::Dataset(ds) => tail_dataset(ds, n),
    }
}

fn head_dataset(ds: &Dataset, n: usize) -> Result<Batch> {
    let full = full_schema(&data_schema(&ds.files[0].path)?, &ds.partition_cols);
    let mut out = Vec::new();
    let mut remaining = n;
    for f in &ds.files {
        if remaining == 0 {
            break;
        }
        let (_s, batches) = head_file(&f.path, remaining)?;
        for b in batches {
            if remaining == 0 {
                break;
            }
            let take = remaining.min(b.num_rows());
            let sliced = b.slice(0, take);
            out.push(append_partitions(&sliced, &f.partition_values, &full)?);
            remaining -= take;
        }
    }
    Ok(Batch {
        schema: full,
        batches: out,
    })
}

fn tail_dataset(ds: &Dataset, n: usize) -> Result<Batch> {
    let full = full_schema(&data_schema(&ds.files[0].path)?, &ds.partition_cols);
    let mut parts: Vec<RecordBatch> = Vec::new();
    let mut remaining = n;
    // 从最后一个文件往前取，直到凑够 n 行。
    for f in ds.files.iter().rev() {
        if remaining == 0 {
            break;
        }
        let (schema, batches) = tail_file(&f.path, remaining)?;
        if batches.is_empty() {
            continue;
        }
        let one = concat_batches(&schema, &batches)?;
        let rows = one.num_rows();
        let take = remaining.min(rows);
        let sliced = one.slice(rows - take, take);
        parts.push(append_partitions(&sliced, &f.partition_values, &full)?);
        remaining -= take;
    }
    parts.reverse();
    Ok(Batch {
        schema: full,
        batches: parts,
    })
}
