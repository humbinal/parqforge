use std::{collections::HashSet, path::Path};

use crate::{
    Error, Result,
    reader::{column_order, open_builder},
    source::{PartitionedFile, discover_files, partition_keys, source_metadata},
    type_name::{field_type_name, matching_child},
};
use arrow::datatypes::{DataType, Fields, SchemaRef};

#[derive(Default)]
pub struct CheckReport {
    pub files: usize,
    pub read_errors: usize,
    pub schema_errors: usize,
    /// The first issues in file path order, limited by the caller.
    pub issues: Vec<Error>,
}

impl CheckReport {
    pub fn issue_count(&self) -> usize {
        self.read_errors + self.schema_errors
    }

    fn record(&mut self, issue: Error, max_details: usize) {
        match &issue {
            Error::DatasetSchema { .. } => self.schema_errors += 1,
            _ => self.read_errors += 1,
        }
        if self.issues.len() < max_details {
            self.issues.push(issue);
        }
    }
}

fn discover(path: &Path) -> Result<Vec<PartitionedFile>> {
    let metadata = source_metadata(path)?;
    let files = if metadata.is_dir() {
        let mut first = None;
        let mut discovered = 0;
        discover_files(path, |file| {
            discovered += 1;
            let keys = partition_keys(file);
            validate_partition_keys(&keys, &file.path)?;
            if let Some((expected, example)) = &first {
                if &keys != expected {
                    return Err(Error::InconsistentPartitioning(format!(
                        "after finding {discovered} Parquet files, expected partition keys {expected:?} as in {}, found {keys:?} at {}",
                        example,
                        file.path.display()
                    )));
                }
            } else {
                first = Some((keys, file.path.display().to_string()));
            }
            Ok(())
        })?
    } else if metadata.is_file() {
        vec![PartitionedFile {
            path: path.to_owned(),
            partition_values: Vec::new(),
        }]
    } else {
        return Err(Error::NotFound(path.to_owned()));
    };
    Ok(files)
}

/// The Arrow schema governs decoding, while Parquet annotations distinguish
/// logical types that have identical storage, such as UUID and bytes(16).
struct Reference {
    schema: SchemaRef,
    types: Vec<String>,
}

impl Reference {
    fn compare(&self, actual: &SchemaRef, types: &[String], path: &Path) -> Result<()> {
        let order = column_order(&self.schema, actual, path);
        for (i, field) in self.schema.fields().iter().enumerate() {
            let j = match &order {
                Ok(None) => i,
                Ok(Some(indices)) => indices[i],
                Err(_) => {
                    // Prefer a detailed type error when both fields are present.
                    let Ok(j) = actual.index_of(field.name()) else {
                        continue;
                    };
                    j
                }
            };
            let found = actual.field(j);
            if types[j] != self.types[i] || found.data_type() != field.data_type() {
                return Err(Error::DatasetSchema {
                    path: path.to_owned(),
                    reason: format!(
                        "column {:?} has type {} (Arrow {}), expected {} (Arrow {})",
                        field.name(),
                        types[j],
                        found.data_type(),
                        self.types[i],
                        field.data_type()
                    ),
                });
            }
        }
        order.map(|_| ())
    }
}

/// Fail fast on layout conflicts, then count every metadata error in path order.
pub fn check(path: &Path, max_details: usize) -> Result<CheckReport> {
    let files = discover(path)?;
    let mut report = CheckReport {
        files: files.len(),
        ..Default::default()
    };
    let mut reference: Option<Reference> = None;
    for file in files {
        let builder = match open_builder(&file.path) {
            Ok(builder) => builder,
            Err(error) => {
                report.record(error, max_details);
                continue;
            }
        };
        let schema = builder.schema();
        if let Err(error) = validate_fields(schema.fields(), &file.path) {
            report.record(error, max_details);
            continue;
        }
        if let Some(key) = file
            .partition_values
            .iter()
            .map(|(key, _)| key)
            .find(|key| schema.index_of(key).is_ok())
        {
            report.record(
                Error::DatasetSchema {
                    path: file.path.clone(),
                    reason: format!("column {key:?} conflicts with a partition column"),
                },
                max_details,
            );
        }
        let nodes = builder.parquet_schema().root_schema().get_fields();
        let types: Vec<_> = schema
            .fields()
            .iter()
            .enumerate()
            .map(|(i, field)| {
                let node = matching_child(nodes, i, field.name()).map(|(_, node)| node);
                field_type_name(field, node)
            })
            .collect();
        if let Some(expected) = &reference {
            if let Err(error) = expected.compare(schema, &types, &file.path) {
                report.record(error, max_details);
            }
        } else {
            reference = Some(Reference {
                schema: schema.clone(),
                types,
            });
        }
    }
    Ok(report)
}

pub fn validate_partition_keys(keys: &[String], path: &Path) -> Result<()> {
    if keys.iter().collect::<HashSet<_>>().len() != keys.len() {
        return Err(Error::InconsistentPartitioning(format!(
            "duplicate partition keys {keys:?} at {}",
            path.display()
        )));
    }
    Ok(())
}

/// Check names within each struct, including structs nested inside containers.
pub fn validate_fields(fields: &Fields, path: &Path) -> Result<()> {
    fn visit(fields: &Fields, path: &Path, parent: &str) -> Result<()> {
        use DataType::*;
        let mut names = HashSet::new();
        for field in fields {
            if !names.insert(field.name()) {
                return Err(Error::DatasetSchema {
                    path: path.to_owned(),
                    reason: format!("duplicate column {:?}", format!("{parent}{}", field.name())),
                });
            }
            let mut ty = field.data_type();
            loop {
                ty = match ty {
                    Struct(children) => {
                        visit(children, path, &format!("{parent}{}.", field.name()))?;
                        break;
                    }
                    List(item)
                    | LargeList(item)
                    | ListView(item)
                    | LargeListView(item)
                    | FixedSizeList(item, _)
                    | Map(item, _) => item.data_type(),
                    Dictionary(_, item) => item,
                    _ => break,
                };
            }
        }
        Ok(())
    }
    visit(fields, path, "")
}
