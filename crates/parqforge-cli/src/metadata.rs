//! Presentation of metadata: both commands leave data pages untouched.
use crate::{args::InspectFormat, format, output, table::styled_table};
use anyhow::Result;
use comfy_table::{Cell, ContentArrangement};
use parqforge_core as core;
use std::{io::Write, path::Path, process::ExitCode};

pub(crate) fn check(path: &Path, max_issues: usize) -> Result<ExitCode> {
    let report = match core::check(path, max_issues) {
        Err(error @ core::Error::InconsistentPartitioning(_)) => {
            eprintln!("Stopped during directory discovery: {error}");
            eprintln!(
                "Specify a single dataset root for pqx check. If the root is correct, check the partition layout."
            );
            return Ok(ExitCode::FAILURE);
        }
        result => result?,
    };
    let issue_count = report.issue_count();
    let files = if report.files == 1 { "file" } else { "files" };
    if issue_count == 0 {
        output::stdout(|out| {
            writeln!(
                out,
                "Checked {} {files}. Metadata, field types and partition layout OK.",
                report.files
            )?;
            Ok(())
        })?;
        return Ok(ExitCode::SUCCESS);
    }
    let issues = if issue_count == 1 { "issue" } else { "issues" };
    eprintln!(
        "Checked {} {files}. Found {} {issues} (read: {}, schema: {}).",
        report.files, issue_count, report.read_errors, report.schema_errors
    );
    for issue in &report.issues {
        eprintln!("{issue}");
    }
    let omitted = issue_count - report.issues.len();
    if omitted > 0 && max_issues > 0 {
        eprintln!("Details omitted: {omitted}. Use --max-issues to change the limit.");
    }
    if report.schema_errors > 0 && path.is_dir() && max_issues > 0 {
        eprintln!("If this path contains separate datasets, run check on each dataset root.");
    }
    Ok(ExitCode::FAILURE)
}

fn inspect_json(info: &core::SchemaInfo, schema_only: bool) -> serde_json::Value {
    let columns: Vec<_> = info
        .columns
        .iter()
        .map(|column| {
            let mut entry = serde_json::json!({
                "name": column.name,
                "type": column.display_type,
                "arrow_type": column.arrow_type,
                "physical_type": column.physical_type,
                "logical_type": column.logical_type,
                "nullable": column.nullable,
                "kind": if column.is_partition { "partition" } else { "data" },
            });
            if !schema_only {
                entry["compression"] = serde_json::json!(column.compression);
                entry["encodings"] = serde_json::json!(column.encodings);
            }
            entry
        })
        .collect();

    let mut output = serde_json::json!({
        "columns": columns,
        "files": info.num_files,
        "partition_columns": info.partition_cols,
    });
    if !schema_only {
        output["rows"] = serde_json::json!(info.num_rows);
        output["row_groups"] = serde_json::json!(info.num_row_groups);
        output["storage_scope"] = serde_json::json!("first_row_group");
    }
    if let Some(source) = &info.schema_source {
        output["schema_source"] = serde_json::json!(source.to_string_lossy());
        output["schema_scope"] = serde_json::json!("first_file");
    }
    output
}

pub(crate) fn inspect(
    path: &Path,
    format: InspectFormat,
    schema_only: bool,
    out: &mut dyn Write,
) -> Result<()> {
    let src = core::open(path)?;
    let info = if schema_only {
        core::schema_only(&src)?
    } else {
        core::schema_info(&src)?
    };

    if matches!(format, InspectFormat::Json) {
        writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&inspect_json(&info, schema_only))?
        )?;
        return Ok(());
    }

    let mut t = styled_table(ContentArrangement::Dynamic);
    let mut headers = vec!["column", "type", "nullable", "kind"];
    if !schema_only {
        headers.extend(["compression", "encodings"]);
    }
    t.set_header(headers.into_iter().map(Cell::new));
    for c in &info.columns {
        let mut row = vec![
            format::cell(&c.name, usize::MAX)?,
            format::cell(&c.display_type, usize::MAX)?,
            c.nullable.to_string(),
            if c.is_partition { "partition" } else { "data" }.to_string(),
        ];
        if !schema_only {
            row.extend([
                c.compression.clone().unwrap_or_default(),
                c.encodings.clone().unwrap_or_default(),
            ]);
        }
        t.add_row(row);
    }
    if let Some(source) = &info.schema_source {
        writeln!(
            out,
            "Schema source: {}",
            format::cell(source.display(), usize::MAX)?
        )?;
        writeln!(
            out,
            "Uses the first file in path order plus partition columns. Schemas of other files are not compared.\n"
        )?;
    }
    writeln!(out, "{t}")?;
    if !schema_only {
        write!(
            out,
            "Rows: {}  Row groups: {}  ",
            info.num_rows, info.num_row_groups
        )?;
    }
    write!(out, "Files: {}", info.num_files)?;
    if !info.partition_cols.is_empty() {
        write!(
            out,
            "  Partitions: {}",
            format::cell(info.partition_cols.join(", "), usize::MAX)?
        )?;
    }
    if !schema_only {
        write!(out, "  Storage: first row group")?;
    }
    writeln!(out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn inspect_json_maps_schema_metadata() {
        let info = core::SchemaInfo {
            columns: vec![
                core::ColumnInfo {
                    name: "id".to_string(),
                    display_type: "int64".to_string(),
                    arrow_type: "Int64".to_string(),
                    physical_type: Some("INT64".to_string()),
                    logical_type: None,
                    nullable: false,
                    is_partition: false,
                    compression: Some("ZSTD".to_string()),
                    encodings: Some("PLAIN".to_string()),
                },
                core::ColumnInfo {
                    name: "region".to_string(),
                    display_type: "string".to_string(),
                    arrow_type: "Utf8".to_string(),
                    physical_type: None,
                    logical_type: None,
                    nullable: true,
                    is_partition: true,
                    compression: None,
                    encodings: None,
                },
            ],
            schema_source: Some(PathBuf::from("part.parquet")),
            num_rows: 42,
            num_row_groups: 2,
            num_files: 3,
            partition_cols: vec!["region".to_string()],
        };

        assert_eq!(
            inspect_json(&info, false),
            serde_json::json!({
                "columns": [
                    {
                        "name": "id",
                        "type": "int64",
                        "arrow_type": "Int64",
                        "physical_type": "INT64",
                        "logical_type": null,
                        "nullable": false,
                        "kind": "data",
                        "compression": "ZSTD",
                        "encodings": "PLAIN",
                    },
                    {
                        "name": "region",
                        "type": "string",
                        "arrow_type": "Utf8",
                        "physical_type": null,
                        "logical_type": null,
                        "nullable": true,
                        "kind": "partition",
                        "compression": null,
                        "encodings": null,
                    },
                ],
                "schema_source": "part.parquet",
                "schema_scope": "first_file",
                "storage_scope": "first_row_group",
                "rows": 42,
                "row_groups": 2,
                "files": 3,
                "partition_columns": ["region"],
            })
        );
    }
}
