//! Metadata checks and early rejection of inconsistent dataset roots.
use super::common::{pqx, text, write_rows};
use arrow::array::{Int64Array, StringArray};
use serde_json::Value;
use std::{fs, sync::Arc};

#[test]
fn check_accumulates_issues_and_schema_only_reads_the_representative_footer() {
    let dir = tempfile::tempdir().unwrap();
    write_rows(
        &dir.path().join("day=01/a.parquet"),
        vec![("id", Arc::new(Int64Array::from(vec![1])))],
    );
    fs::write(dir.path().join("day=01/broken.parquet"), b"invalid footer").unwrap();
    write_rows(
        &dir.path().join("day=02/type.parquet"),
        vec![("id", Arc::new(StringArray::from(vec!["x"])))],
    );
    fs::write(dir.path().join("day=02/corrupt.parquet"), b"invalid footer").unwrap();

    let report = pqx("check", dir.path(), &[]);
    assert_eq!(report.status.code(), Some(1));
    let stderr = String::from_utf8(report.stderr).unwrap();
    for name in ["broken.parquet", "type.parquet", "corrupt.parquet"] {
        assert!(stderr.contains(name), "{stderr}");
    }
    let schema: Value = serde_json::from_str(&text(pqx(
        "inspect",
        dir.path(),
        &["--schema-only", "--format", "json"],
    )))
    .unwrap();
    assert_eq!(schema["files"], 4);
    assert_eq!(schema["columns"][0]["name"], "id");
    assert!(schema.get("rows").is_none());
    assert!(schema.get("row_groups").is_none());
    assert!(schema["columns"][0].get("compression").is_none());
    assert!(!pqx("inspect", dir.path(), &[]).status.success());

    write_rows(
        &dir.path().join("month=12/wrong-key.parquet"),
        vec![("id", Arc::new(Int64Array::from(vec![3])))],
    );
    let stderr = String::from_utf8(pqx("check", dir.path(), &[]).stderr).unwrap();
    assert!(
        stderr.contains("expected partition keys") && stderr.contains("wrong-key.parquet"),
        "{stderr}"
    );
    assert!(
        !stderr.contains("Checked ") && !stderr.contains("cannot read"),
        "{stderr}"
    );
}

#[test]
fn check_stops_at_conflicting_branches_before_reading_footers() {
    let dir = tempfile::tempdir().unwrap();
    for branch in ["sales/day=01", "logs/month=12"] {
        let folder = dir.path().join(branch);
        fs::create_dir_all(&folder).unwrap();
        for i in 0..50 {
            fs::write(folder.join(format!("{i}.PARQUET")), b"invalid").unwrap();
        }
    }
    let output = pqx("check", dir.path(), &["--max-issues", "0"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    for part in [
        "Stopped during directory discovery",
        "after finding 2 Parquet files",
        "single dataset root",
        "day=01",
        "month=12",
    ] {
        assert!(stderr.contains(part), "{stderr}");
    }
    assert!(
        !stderr.contains("Checked ") && !stderr.contains("cannot read"),
        "{stderr}"
    );
}

#[test]
fn check_rejects_duplicate_keys_but_ignores_empty_branches() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("logs/month=12")).unwrap();
    write_rows(
        &dir.path().join("day=01/data.parquet"),
        vec![("id", Arc::new(Int64Array::from(vec![1])))],
    );
    assert!(pqx("check", dir.path(), &[]).status.success());
    let nested = dir.path().join("day=01/day=02");
    fs::create_dir_all(&nested).unwrap();
    fs::write(nested.join("dup.parquet"), b"invalid").unwrap();
    let output = pqx("check", dir.path(), &[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("duplicate partition keys")
    );
}

#[test]
fn check_limits_details_and_counts_all_issues_with_consistent_partitions() {
    let dir = tempfile::tempdir().unwrap();
    write_rows(
        &dir.path().join("dataset-a/day=01/part.parquet"),
        vec![("id", Arc::new(Int64Array::from(vec![1])))],
    );
    for index in 0..25 {
        let path = dir
            .path()
            .join(format!("dataset-b/day={index:02}/nested/part.parquet"));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"invalid footer").unwrap();
    }

    for (options, details) in [
        (&[][..], 20),
        (&["--max-issues", "0"][..], 0),
        (&["--max-issues", "7"][..], 7),
    ] {
        let output = pqx("check", dir.path(), options);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            stderr.contains("Checked 26 files. Found 25 issues (read: 25, schema: 0)."),
            "{stderr}"
        );
        assert_eq!(
            stderr
                .lines()
                .filter(|line| line.contains("part.parquet"))
                .count(),
            details,
            "{stderr}"
        );
        if details == 0 {
            assert_eq!(stderr.lines().count(), 1, "{stderr}");
        } else {
            assert!(
                stderr.contains(&format!("Details omitted: {}", 25 - details)),
                "{stderr}"
            );
        }
    }
}
