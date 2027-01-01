use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use parquet::{
    basic::{ConvertedType, Type as PhysicalType},
    schema::types::Type,
};

use crate::reader::open_builder;
use crate::source::DataSource;
use crate::type_name::{field_type_name, matching_child};
use crate::{Error, Result};

/// 单列元信息。
pub struct ColumnInfo {
    pub name: String,
    /// Stable type name shared by the desktop and CLI.
    pub display_type: String,
    /// The Arrow reader's type name, retained for diagnostics.
    pub arrow_type: String,
    pub physical_type: Option<String>,
    pub logical_type: Option<String>,
    pub nullable: bool,
    pub is_partition: bool,
    pub compression: Option<String>,
    pub encodings: Option<String>,
}

/// schema + 文件级元数据概览。
pub struct SchemaInfo {
    pub columns: Vec<ColumnInfo>,
    /// File supplying the schema, relative to the dataset root. Set for directories.
    pub schema_source: Option<PathBuf>,
    pub num_rows: usize,
    pub num_row_groups: usize,
    pub num_files: usize,
    pub partition_cols: Vec<String>,
}

pub fn schema_info(src: &DataSource) -> Result<SchemaInfo> {
    read_schema_info(src, true)
}

/// Read the representative schema. Directory row and row-group counts cover the representative file only.
pub fn schema_only(src: &DataSource) -> Result<SchemaInfo> {
    read_schema_info(src, false)
}

fn read_schema_info(src: &DataSource, count_dataset: bool) -> Result<SchemaInfo> {
    match src {
        DataSource::File(p) => file_schema_info(p, count_dataset),
        DataSource::Dataset(ds) => {
            let (first, rest) = ds
                .files
                .split_first()
                .ok_or_else(|| Error::EmptyDataset(ds.root.clone()))?;
            let mut info = file_schema_info(&first.path, count_dataset)?;
            info.schema_source = Some(
                first
                    .path
                    .strip_prefix(&ds.root)
                    .unwrap_or(&first.path)
                    .to_owned(),
            );
            for c in &ds.partition_cols {
                info.columns.push(ColumnInfo {
                    name: c.clone(),
                    display_type: "string".to_string(),
                    arrow_type: "Utf8".to_string(),
                    physical_type: None,
                    logical_type: None,
                    nullable: true,
                    is_partition: true,
                    compression: None,
                    encodings: None,
                });
            }
            if count_dataset {
                for file in rest {
                    let builder = open_builder(&file.path)?;
                    let metadata = builder.metadata();
                    info.num_rows += metadata.file_metadata().num_rows().max(0) as usize;
                    info.num_row_groups += metadata.num_row_groups();
                }
            }
            info.num_files = ds.files.len();
            info.partition_cols = ds.partition_cols.clone();
            Ok(info)
        }
    }
}

fn file_schema_info(path: &Path, include_storage: bool) -> Result<SchemaInfo> {
    let builder = open_builder(path)?;
    let schema = builder.schema();
    let meta = builder.metadata();
    let descriptor = builder.parquet_schema();
    let nodes = descriptor.root_schema().get_fields();
    let mut storage = (0..nodes.len())
        .map(|_| (BTreeSet::new(), BTreeSet::new()))
        .collect::<Vec<_>>();
    if include_storage && meta.num_row_groups() > 0 {
        for (leaf, chunk) in meta.row_group(0).columns().iter().enumerate() {
            let (compression, encodings) = &mut storage[descriptor.get_column_root_idx(leaf)];
            compression.insert(format!("{:?}", chunk.compression()));
            encodings.extend(chunk.encodings().map(|encoding| format!("{encoding:?}")));
        }
    }

    let mut columns = Vec::with_capacity(schema.fields().len());
    for (i, field) in schema.fields().iter().enumerate() {
        let matched = matching_child(nodes, i, field.name());
        let node = matched.map(|(_, node)| node);
        let storage = matched.and_then(|(index, _)| storage.get(index));
        columns.push(ColumnInfo {
            name: field.name().clone(),
            display_type: field_type_name(field, node),
            arrow_type: format!("{}", field.data_type()),
            physical_type: node.and_then(physical_name),
            logical_type: node.and_then(logical_name),
            nullable: field.is_nullable(),
            is_partition: false,
            compression: storage.and_then(|(compressions, _)| joined(compressions)),
            encodings: storage.and_then(|(_, encodings)| joined(encodings)),
        });
    }

    Ok(SchemaInfo {
        columns,
        schema_source: None,
        num_rows: meta.file_metadata().num_rows().max(0) as usize,
        num_row_groups: meta.num_row_groups(),
        num_files: 1,
        partition_cols: vec![],
    })
}

fn joined(values: &BTreeSet<String>) -> Option<String> {
    (!values.is_empty()).then(|| {
        values
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(",")
    })
}

fn physical_name(node: &Type) -> Option<String> {
    let Type::PrimitiveType {
        physical_type,
        type_length,
        ..
    } = node
    else {
        return None;
    };
    Some(match physical_type {
        PhysicalType::FIXED_LEN_BYTE_ARRAY => format!("{physical_type}({type_length})"),
        _ => physical_type.to_string(),
    })
}

fn logical_name(node: &Type) -> Option<String> {
    let info = node.get_basic_info();
    if let Some(logical) = info.logical_type_ref() {
        Some(format!("{logical:?}"))
    } else {
        let converted = info.converted_type();
        (converted != ConvertedType::NONE).then(|| converted.to_string())
    }
}
