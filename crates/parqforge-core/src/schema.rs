use std::fs::File;
use std::path::Path;

use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;

use crate::source::DataSource;
use crate::{Error, Result};

/// 单列元信息。
pub struct ColumnInfo {
    pub name: String,
    pub arrow_type: String,
    pub nullable: bool,
    pub is_partition: bool,
    pub compression: Option<String>,
    pub encodings: Option<String>,
}

/// schema + 文件级元数据概览。
pub struct SchemaInfo {
    pub columns: Vec<ColumnInfo>,
    pub num_rows: usize,
    pub num_row_groups: usize,
    pub num_files: usize,
    pub partition_cols: Vec<String>,
}

pub fn schema_info(src: &DataSource) -> Result<SchemaInfo> {
    match src {
        DataSource::File(p) => file_schema_info(p),
        DataSource::Dataset(ds) => {
            let mut info = file_schema_info(&ds.files[0].path)?;
            for c in &ds.partition_cols {
                info.columns.push(ColumnInfo {
                    name: c.clone(),
                    arrow_type: "Utf8".to_string(),
                    nullable: true,
                    is_partition: true,
                    compression: None,
                    encodings: None,
                });
            }
            info.num_rows = crate::reader::row_count(src)?;
            info.num_files = ds.files.len();
            info.partition_cols = ds.partition_cols.clone();
            Ok(info)
        }
    }
}

fn file_schema_info(path: &Path) -> Result<SchemaInfo> {
    let file = File::open(path).map_err(|e| Error::Io {
        path: path.to_path_buf(),
        source: e,
    })?;
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)?;
    let schema = builder.schema().clone();
    let meta = builder.metadata();
    let has_rg = meta.num_row_groups() > 0;

    let mut columns = Vec::new();
    for (i, field) in schema.fields().iter().enumerate() {
        // 元数据列序与 Arrow schema 字段的对应关系按 flat schema 处理；嵌套字段的
        // compression/encoding 展示可能是近似值。
        let (compression, encodings) = if has_rg && i < meta.row_group(0).num_columns() {
            let cc = meta.row_group(0).column(i);
            let enc = cc
                .encodings()
                .map(|e| format!("{e:?}"))
                .collect::<Vec<_>>()
                .join(",");
            (Some(format!("{:?}", cc.compression())), Some(enc))
        } else {
            (None, None)
        };
        columns.push(ColumnInfo {
            name: field.name().clone(),
            arrow_type: format!("{}", field.data_type()),
            nullable: field.is_nullable(),
            is_partition: false,
            compression,
            encodings,
        });
    }

    Ok(SchemaInfo {
        columns,
        num_rows: meta.file_metadata().num_rows().max(0) as usize,
        num_row_groups: meta.num_row_groups(),
        num_files: 1,
        partition_cols: vec![],
    })
}
