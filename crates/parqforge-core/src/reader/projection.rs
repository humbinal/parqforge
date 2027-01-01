//! Plan data and partition columns once per file. Both full and projected reads use the same batch assembly.
use std::{collections::HashSet, sync::Arc};

use arrow::array::{ArrayRef, StringArray};
use arrow::datatypes::{Schema, SchemaRef};
use arrow::record_batch::{RecordBatch, RecordBatchOptions};
use parquet::arrow::ProjectionMask;

use super::FileReader;
use crate::{Error, Result};

pub(super) struct Selection {
    pub(super) schema: SchemaRef,
    indices: Vec<usize>,
    data_fields: usize,
}

impl Selection {
    pub(super) fn new(
        schema: &SchemaRef,
        data_fields: usize,
        names: &[String],
    ) -> Result<Option<Self>> {
        if names.is_empty() {
            return Ok(None);
        }
        let mut seen = HashSet::new();
        let mut indices = Vec::with_capacity(names.len());
        for name in names {
            if !seen.insert(name) {
                return Err(Error::ColumnSelection(format!(
                    "column {name:?} was requested more than once"
                )));
            }
            let mut matching = schema
                .fields()
                .iter()
                .enumerate()
                .filter(|(_, field)| field.name() == name);
            let (index, _) = matching
                .next()
                .ok_or_else(|| Error::ColumnSelection(format!("unknown column {name:?}")))?;
            if matching.next().is_some() {
                return Err(Error::ColumnSelection(format!(
                    "column {name:?} is ambiguous"
                )));
            }
            indices.push(index);
        }
        let fields = indices
            .iter()
            .map(|&index| schema.fields()[index].clone())
            .collect::<Vec<_>>();
        Ok(Some(Self {
            schema: Arc::new(Schema::new_with_metadata(fields, schema.metadata().clone())),
            indices,
            data_fields,
        }))
    }

    pub(super) fn prepare(
        &self,
        builder: FileReader,
        order: Option<&[usize]>,
    ) -> (FileReader, FileProjection) {
        let file_index = |index| order.map_or(index, |indices| indices[index]);
        let mut roots = self
            .indices
            .iter()
            .copied()
            .filter(|&index| index < self.data_fields)
            .map(file_index)
            .collect::<Vec<_>>();
        // The Parquet reader returns selected roots in file order.
        roots.sort_unstable();
        let columns = self
            .indices
            .iter()
            .map(|&index| {
                if index < self.data_fields {
                    Column::Data(
                        roots
                            .binary_search(&file_index(index))
                            .expect("requested root is selected"),
                    )
                } else {
                    Column::Partition(index - self.data_fields)
                }
            })
            .collect();
        let mask = ProjectionMask::roots(builder.parquet_schema(), roots);
        (
            builder.with_projection(mask),
            FileProjection {
                schema: self.schema.clone(),
                columns,
            },
        )
    }
}

enum Column {
    Data(usize),
    Partition(usize),
}

pub(super) struct FileProjection {
    schema: SchemaRef,
    columns: Vec<Column>,
}

impl FileProjection {
    pub(super) fn all(schema: SchemaRef, data_fields: usize, order: Option<&[usize]>) -> Self {
        let data = (0..data_fields).map(|i| Column::Data(order.map_or(i, |order| order[i])));
        let partitions = (0..schema.fields().len() - data_fields).map(Column::Partition);
        Self {
            schema,
            columns: data.chain(partitions).collect(),
        }
    }

    pub(super) fn apply(
        &self,
        batch: &RecordBatch,
        partitions: &[(String, String)],
    ) -> Result<RecordBatch> {
        let columns = self
            .columns
            .iter()
            .map(|column| -> ArrayRef {
                match *column {
                    Column::Data(index) => batch.column(index).clone(),
                    Column::Partition(index) => {
                        let value = partitions[index].1.as_str();
                        Arc::new(StringArray::from_iter_values(std::iter::repeat_n(
                            value,
                            batch.num_rows(),
                        )))
                    }
                }
            })
            .collect();
        let options = RecordBatchOptions::new().with_row_count(Some(batch.num_rows()));
        Ok(RecordBatch::try_new_with_options(
            self.schema.clone(),
            columns,
            &options,
        )?)
    }
}
