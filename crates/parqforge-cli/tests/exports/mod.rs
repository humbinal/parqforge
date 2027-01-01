//! File publication, format fidelity, completions and early pipe closure.
use super::common::{self, json_lines, pqx, text, write_ids, write_rows};
use arrow::{
    array::{ArrayRef, BooleanArray, Int64Array, StringArray},
    record_batch::RecordBatch,
};
use serde_json::{Value, json};
#[cfg(unix)]
use std::path::Path;
use std::{fs, sync::Arc};

#[test]
fn row_formats_preserve_values_and_csv_quoting() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("data.parquet");
    let phrase = "comma, quote \" and\nline";
    write_rows(
        &file,
        vec![
            (
                "message",
                Arc::new(StringArray::from(vec![Some(phrase), None])),
            ),
            (
                "active",
                Arc::new(BooleanArray::from(vec![Some(true), Some(false)])),
            ),
        ],
    );
    assert_eq!(
        json_lines(pqx("head", &file, &["--format", "jsonl"])),
        [
            json!({"message": phrase, "active": true}),
            json!({"message": null, "active": false}),
        ]
    );
    let output = text(pqx(
        "cat",
        &file,
        &["--all", "--columns", "active,message", "--format", "csv"],
    ));
    let mut csv = csv::Reader::from_reader(output.as_bytes());
    assert_eq!(
        csv.headers().unwrap().iter().collect::<Vec<_>>(),
        ["active", "message"]
    );
    let rows: Vec<_> = csv.records().map(|r| r.unwrap()).collect();
    assert_eq!(&rows[0][1], phrase);
    assert_eq!(&rows[1][1], "");
    assert_eq!(
        text(pqx("head", &file, &["--format", "csv", "--offset", "99"])),
        "message,active\n"
    );
}

#[test]
fn stream_aligns_columns_and_partitions_and_repeats_only_table_headers() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let range = |start| -> ArrayRef { Arc::new(Int64Array::from_iter_values(start..start + 150)) };
    write_rows(
        &root.join("day=01/a.parquet"),
        vec![("a", range(0)), ("b", range(1000))],
    );
    write_rows(
        &root.join("day=02/b.parquet"),
        vec![("b", range(1150)), ("a", range(150))],
    );
    let csv = text(pqx(
        "cat",
        root,
        &["--all", "--columns", "day,b,a", "--format", "csv"],
    ));
    assert_eq!(csv.lines().count(), 301);
    assert_eq!(csv.lines().next(), Some("day,b,a"));
    assert_eq!(csv.lines().nth(151), Some("02,1150,150"));
    let rows = json_lines(pqx("cat", root, &["--all", "--format", "jsonl"]));
    assert_eq!(rows.len(), 300);
    assert_eq!(rows[299], json!({"a":299,"b":1299,"day":"02"}));
    let table = text(pqx("cat", root, &["--all", "--columns", "a"]));
    assert_eq!(table.matches("| #").count(), 2);
    assert_eq!(
        table.lines().filter(|line| line.starts_with('|')).count(),
        302
    );
    assert!(table.contains("[300 rows x 1 column]"));
    assert!(
        table
            .lines()
            .any(|line| line.starts_with("| 257 ") && line.contains("256 "))
    );
}

#[test]
fn closing_a_pipe_stops_the_scan_before_the_next_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let values = StringArray::from_iter_values(std::iter::repeat_n("x".repeat(80), 65_536));
    let batch = RecordBatch::try_from_iter([("value", Arc::new(values) as ArrayRef)]).unwrap();
    common::write_batch(&root.join("a.parquet"), &batch, None);
    fs::write(root.join("z.parquet"), b"bad footer").unwrap();

    for format in ["table", "csv", "jsonl"] {
        common::close_pipe("cat", root, &["--all", "--format", format], 128);
    }
}

#[test]
fn output_extension_selects_the_format_and_cat_exports_all_rows() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("input.parquet");
    write_ids(&input, &(0..50).collect::<Vec<_>>());
    let folder = dir.path().join("数据 导出");
    for (cmd, ext, format) in [
        ("head", "CSV", "csv"),
        ("tail", "jsonl", "jsonl"),
        ("cat", "json", "json"),
        ("cat", "ndjson", "jsonl"),
        ("cat", "txt", "table"),
    ] {
        let file = folder.join(format!("sample.{ext}"));
        let saved = pqx(cmd, &input, &["-o", file.to_str().unwrap()]);
        assert!(saved.status.success(), "{saved:?}");
        assert!(saved.stdout.is_empty());
        let message = String::from_utf8(saved.stderr).unwrap();
        assert!(message.contains(file.to_str().unwrap()));
        assert!(!message.contains("Directory:"));
        let rows = if cmd == "cat" { 50 } else { 10 };
        assert!(message.contains(&format!("Rows: {rows}  Columns: 1  Size:")));
        let direct = if cmd == "cat" {
            pqx(cmd, &input, &["--all", "--format", format])
        } else {
            pqx(cmd, &input, &["--format", format])
        };
        assert!(direct.status.success() && direct.stderr.is_empty());
        if format == "table" {
            let table = String::from_utf8(direct.stdout.clone()).unwrap();
            assert_eq!(
                fs::read_to_string(file).unwrap(),
                table.strip_suffix("[50 rows x 1 column]\n").unwrap()
            );
        } else {
            assert_eq!(fs::read(file).unwrap(), direct.stdout);
        }
        if format == "json" {
            let rows: Vec<Value> = serde_json::from_slice(&direct.stdout).unwrap();
            assert_eq!(rows.len(), 50);
            assert_eq!(rows[20]["id"], 20);
        }
    }
    let other = folder.join("report.data");
    let path = other.to_str().unwrap();
    assert!(!pqx("head", &input, &["-o", path]).status.success());
    assert!(
        pqx(
            "head",
            &input,
            &["--format", "json", "--output", path, "--offset", "50"]
        )
        .status
        .success()
    );
    assert_eq!(fs::read(&other).unwrap(), b"[]");
}

#[test]
fn file_exports_preserve_existing_files_and_discard_failed_writes() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let input = data.join("a.parquet");
    write_ids(&input, &[1, 2]);
    let file = dir.path().join("out.csv");
    let path = file.to_str().unwrap();
    fs::write(&file, "previous").unwrap();
    assert!(!pqx("cat", &data, &["--all", "-o", path]).status.success());
    assert_eq!(fs::read(&file).unwrap(), b"previous");
    fs::write(data.join("broken.parquet"), b"bad footer").unwrap();
    let failed = pqx("cat", &data, &["--all", "-o", path, "--force"]);
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("broken.parquet"));
    assert_eq!(fs::read(&file).unwrap(), b"previous");
    let new = dir.path().join("new.json");
    assert!(
        !pqx("cat", &data, &["--all", "-o", new.to_str().unwrap()])
            .status
            .success()
    );
    assert!(!new.exists());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    assert!(
        pqx("cat", &input, &["--all", "-o", path, "--force"])
            .status
            .success()
    );
    assert_eq!(fs::read(&file).unwrap(), b"id\n1\n2\n");
    let before = fs::read(&input).unwrap();
    assert!(
        !pqx(
            "cat",
            &data,
            &[
                "--all",
                "--format",
                "csv",
                "-o",
                input.to_str().unwrap(),
                "--force"
            ]
        )
        .status
        .success()
    );
    assert_eq!(fs::read(&input).unwrap(), before);
}

#[test]
fn completion_files_use_native_names_and_match_stdout() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("completion scripts");
    let path = folder.to_str().unwrap();
    for (shell, name) in [
        ("bash", "pqx.bash"),
        ("zsh", "_pqx"),
        ("fish", "pqx.fish"),
        ("powershell", "_pqx.ps1"),
        ("elvish", "pqx.elv"),
    ] {
        let run = |args: &[&str]| pqx("completions", shell, args);
        let direct = run(&[]);
        assert!(direct.status.success() && direct.stderr.is_empty());
        let saved = run(&["--output-dir", path]);
        assert!(saved.status.success() && saved.stdout.is_empty());
        let message = String::from_utf8(saved.stderr).unwrap();
        assert!(message.contains("completion scripts") && message.contains(name));
        let file = folder.join(name);
        assert_eq!(fs::read(&file).unwrap(), direct.stdout);
        fs::write(&file, b"previous").unwrap();
        assert!(!run(&["-o", path]).status.success());
        assert_eq!(fs::read(&file).unwrap(), b"previous");
        assert!(run(&["-o", path, "--force"]).status.success());
        assert_eq!(fs::read(file).unwrap(), direct.stdout);
    }
}

#[cfg(unix)]
#[test]
fn unix_completions_are_readable_and_exports_stay_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("scripts");
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    for extra in [vec![], vec!["--force"]] {
        let mut flags = vec!["-o", folder.to_str().unwrap()];
        flags.extend(extra);
        let out = pqx("completions", "zsh", &flags);
        assert!(out.status.success());
        assert_eq!(mode(&folder.join("_pqx")), 0o644);
        assert_eq!(mode(&folder) & 0o022, 0);
    }
    let input = dir.path().join("data.parquet");
    write_ids(&input, &[1]);
    let output = dir.path().join("private.csv");
    assert!(
        pqx("cat", &input, &["-o", output.to_str().unwrap()])
            .status
            .success()
    );
    assert_eq!(mode(&output), 0o600);
}
