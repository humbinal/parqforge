//! Resolve columns by name once per file, before projecting or decoding data.
use super::dataset_schema_error;
use crate::Result;
use arrow::datatypes::{DataType, Field, Schema, SchemaRef};
use std::{collections::HashMap, path::Path, sync::Arc};

pub(super) fn column_indices<'a>(
    schema: &'a Schema,
    path: &Path,
) -> Result<HashMap<&'a str, usize>> {
    let mut indices = HashMap::with_capacity(schema.fields().len());
    for (index, field) in schema.fields().iter().enumerate() {
        if indices.insert(field.name().as_str(), index).is_some() {
            return Err(dataset_schema_error(
                path,
                format!("duplicate column {:?}", field.name()),
            ));
        }
    }
    Ok(indices)
}

// Compute this once per file. None means the batch already has the target order.
pub(crate) fn column_order(
    reference: &Schema,
    actual: &Schema,
    path: &Path,
) -> Result<Option<Vec<usize>>> {
    let expected = reference.fields();
    let fields = actual.fields();
    if expected.len() == fields.len()
        && expected.iter().zip(fields).all(|(left, right)| {
            left.name() == right.name()
                && left.data_type() == right.data_type()
                && left.is_nullable() == right.is_nullable()
        })
    {
        return Ok(None);
    }

    let indices = column_indices(actual, path)?;
    let mut order = Vec::with_capacity(expected.len());
    for field in expected {
        let name = field.name();
        let Some(&index) = indices.get(name.as_str()) else {
            return Err(dataset_schema_error(
                path,
                format!("missing column {name:?}"),
            ));
        };
        let found = &fields[index];
        if field.data_type() != found.data_type() {
            return Err(dataset_schema_error(
                path,
                format!(
                    "column {name:?} has type {}, expected {}",
                    found.data_type(),
                    field.data_type()
                ),
            ));
        }
        if field.is_nullable() != found.is_nullable() {
            let expected = if field.is_nullable() {
                "nullable"
            } else {
                "required"
            };
            let found = if found.is_nullable() {
                "nullable"
            } else {
                "required"
            };
            return Err(dataset_schema_error(
                path,
                format!("column {name:?} is {found}, expected {expected}"),
            ));
        }
        order.push(index);
    }
    if fields.len() > expected.len()
        && let Some(extra) = fields.iter().find(|field| {
            !expected
                .iter()
                .any(|expected| expected.name() == field.name())
        })
    {
        return Err(dataset_schema_error(
            path,
            format!("unexpected column {:?}", extra.name()),
        ));
    }
    Ok(Some(order))
}

/// 数据 schema 之后追加分区列；分区值当前统一作为 Utf8 列处理。
pub(super) fn full_schema(data: &SchemaRef, partition_cols: &[String]) -> SchemaRef {
    let mut fields = data.fields().to_vec();
    for c in partition_cols {
        fields.push(Arc::new(Field::new(c, DataType::Utf8, true)));
    }
    Arc::new(Schema::new(fields))
}

#[cfg(test)]
mod tests {
    use super::super::projection::FileProjection;
    use arrow::{
        array::{ArrayRef, Int64Array},
        record_batch::RecordBatch,
    };

    use super::*;

    #[test]
    fn reorders_same_type_columns_without_copying_arrays() -> Result<()> {
        let path = Path::new("day=02/part.parquet");
        let min = Field::new("min_temp", DataType::Int64, false);
        let max = Field::new("max_temp", DataType::Int64, false);
        let reference = Arc::new(Schema::new(vec![min.clone(), max.clone()]));
        let actual = Arc::new(Schema::new(vec![max, min]));
        let high: ArrayRef = Arc::new(Int64Array::from(vec![80]));
        let low: ArrayRef = Arc::new(Int64Array::from(vec![30]));
        let batch = RecordBatch::try_new(actual.clone(), vec![high.clone(), low.clone()])?;
        let order = column_order(&reference, &actual, path)?;
        let schema = full_schema(&reference, &["day".into()]);
        let projection = FileProjection::all(schema, reference.fields().len(), order.as_deref());
        let aligned = projection.apply(&batch, &[("day".into(), "02".into())])?;
        assert_eq!(aligned.schema().field(0).name(), "min_temp");
        assert!(Arc::ptr_eq(aligned.column(0), &low));
        assert!(Arc::ptr_eq(aligned.column(1), &high));
        assert_eq!(column_order(&reference, &reference, path)?, None);
        Ok(())
    }

    #[test]
    fn reports_field_mismatches_with_the_file_path() -> Result<()> {
        let path = Path::new("day=02/part.parquet");
        let id = Field::new("id", DataType::Int64, false);
        let reference = Schema::new(vec![id.clone()]);
        let cases = [
            (vec![], "missing column \"id\""),
            (
                vec![id.clone(), Field::new("extra", DataType::Int64, false)],
                "unexpected column \"extra\"",
            ),
            (vec![id.clone(), id], "duplicate column \"id\""),
            (
                vec![Field::new("id", DataType::Utf8, false)],
                "has type Utf8, expected Int64",
            ),
            (
                vec![Field::new("id", DataType::Int64, true)],
                "is nullable, expected required",
            ),
        ];
        for (fields, reason) in cases {
            let error = column_order(&reference, &Schema::new(fields), path)
                .unwrap_err()
                .to_string();
            assert!(error.contains(&path.display().to_string()), "{error}");
            assert!(error.contains(reason), "{error}");
        }
        Ok(())
    }
}
