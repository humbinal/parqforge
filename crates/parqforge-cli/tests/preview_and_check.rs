//! Row selection and ordering across files, partitions, batches and row groups.
mod check;
mod common;
mod exports;

use arrow::array::{ArrayRef, Int64Array};
use common::{json_lines, pqx, text, write_ids, write_rows};
use serde_json::{Value, json};
use std::{fs, sync::Arc};

#[test]
fn projection_and_offset_work_across_row_groups_and_partition_files() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("day=01/a.parquet");
    let b = dir.path().join("day=02/b.parquet");
    let ints = |values: &[i64]| -> ArrayRef { Arc::new(Int64Array::from(values.to_vec())) };
    write_rows(
        &a,
        vec![("low", ints(&[10, 20])), ("high", ints(&[50, 60]))],
    );
    write_rows(
        &b,
        vec![("high", ints(&[70, 80])), ("low", ints(&[30, 40]))],
    );

    assert_eq!(
        json_lines(pqx(
            "head",
            dir.path(),
            &[
                "--columns",
                "day,low,high",
                "--offset",
                "1",
                "-n",
                "2",
                "--format",
                "jsonl"
            ]
        )),
        [
            json!({"day":"01","low":20,"high":60}),
            json!({"day":"02","low":30,"high":70}),
        ]
    );
    assert_eq!(
        json_lines(pqx(
            "head",
            dir.path(),
            &[
                "--columns",
                "day",
                "--offset",
                "2",
                "-n",
                "1",
                "--format",
                "jsonl"
            ]
        )),
        [json!({"day":"02"})]
    );
    assert_eq!(
        json_lines(pqx(
            "tail",
            dir.path(),
            &["--columns", "low", "-n", "1", "--format", "jsonl"]
        )),
        [json!({"low":40})]
    );
    assert_eq!(
        json_lines(pqx(
            "cat",
            dir.path(),
            &["--columns", "high", "-n", "1", "--format", "jsonl"]
        )),
        [json!({"high":50}), json!({"high":80})]
    );
    assert_eq!(
        json_lines(pqx(
            "head",
            &b,
            &["--columns", "low", "--offset", "1", "--format", "jsonl"]
        )),
        [json!({"low":40})]
    );
    assert!(
        text(pqx("head", dir.path(), &["--offset", "2", "-n", "1"]))
            .lines()
            .any(|line| line.starts_with("| 3 "))
    );
    assert!(pqx("check", dir.path(), &[]).status.success());
    for invalid in ["missing", "low,low"] {
        assert!(
            !pqx("head", dir.path(), &["--columns", invalid])
                .status
                .success()
        );
    }
}

#[test]
fn table_defaults_are_independent_of_machine_formats() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("numbers.parquet");
    write_ids(&file, &(1..=50).collect::<Vec<_>>());
    let table = text(pqx("cat", &file, &[]));
    assert_eq!(table.lines().filter(|s| s.starts_with('|')).count(), 12);
    assert!(table.contains("[10 of 50 rows shown x 1 column]"));
    assert_eq!(table, text(pqx("cat", &file, &["--no-count"])));
    assert_eq!(
        text(pqx("cat", &file, &["--format", "csv"]))
            .lines()
            .count(),
        41
    );
    let rows = json_lines(pqx("cat", &file, &["--format", "jsonl"]));
    assert_eq!(rows.len(), 40);
    assert_eq!(rows[19]["id"], 20);
    assert_eq!(rows[20]["id"], 31);
    assert!(
        !pqx("head", &file, &["--max-colwidth", "0"])
            .status
            .success()
    );
}

#[test]
fn fast_preview_skips_unneeded_footers_but_full_reads_report_the_path() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_ids(&root.join("a.parquet"), &[1, 2, 3, 4, 5]);
    fs::write(root.join("corrupt.parquet"), b"bad footer").unwrap();
    write_ids(&root.join("z.parquet"), &[8, 9, 10]);

    let fast = text(pqx("cat", root, &["--no-count", "-n", "2"]));
    assert!(fast.contains("[4 rows shown x 1 column]"));
    for command in ["cat", "tail"] {
        let quick = text(pqx(command, root, &["--no-count", "-n", "2"]));
        assert!(
            quick
                .lines()
                .any(|line| line.starts_with("| -2 ") && line.contains("9 "))
        );
        assert!(
            quick
                .lines()
                .any(|line| line.starts_with("| -1 ") && line.contains("10 "))
        );
        let exact = pqx(command, root, &["-n", "2"]);
        assert!(!exact.status.success());
        assert!(String::from_utf8_lossy(&exact.stderr).contains("corrupt.parquet"));
    }
    let stream = pqx("cat", root, &["--all", "--format", "csv"]);
    assert!(!stream.status.success());
    assert_eq!(stream.stdout, b"id\n1\n2\n3\n4\n5\n");
    assert!(String::from_utf8_lossy(&stream.stderr).contains("corrupt.parquet"));
}

#[test]
fn fast_cat_avoids_overlap_for_empty_tiny_and_exact_fit_datasets() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_ids(&root.join("a.parquet"), &[]);
    write_ids(&root.join("z.parquet"), &[]);
    for size in 0..=6 {
        write_ids(&root.join("b.parquet"), &(0..size).collect::<Vec<_>>());
        let args = ["--no-count", "-n", "2", "--format", "jsonl"];
        let actual = json_lines(pqx("cat", root, &args));
        let expected: Vec<_> = (0..size)
            .filter(|&i| i < 2 || i >= size - 2)
            .map(|id| json!({"id":id}))
            .collect();
        assert_eq!(actual, expected);
        assert_eq!(
            text(pqx("cat", root, &["--no-count", "-n", "2"])),
            text(pqx("cat", root, &["-n", "2"]))
        );
    }
}

#[test]
fn fast_preserves_order_and_offsets_across_mixed_empty_and_nested_entries() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for (file, rows) in [
        ("01.parquet", &[][..]),
        ("02/part.PARQUET", &[0, 1]),
        ("03.parquet", &[2, 3, 4, 5]),
        ("04/a/part.parquet", &[6, 7, 8]),
        ("05.parquet", &[]),
    ] {
        write_ids(&root.join(file), rows);
    }
    fs::create_dir_all(root.join("00/empty")).unwrap();
    fs::create_dir_all(root.join("06/empty")).unwrap();
    for cmd in ["head", "tail", "cat"] {
        for n in ["1", "3", "4", "5", "10"] {
            let mut args = vec!["--format", "jsonl", "-n", n];
            if cmd == "head" {
                args.extend(["--offset", "2"]);
            }
            let expected = text(pqx(cmd, root, &args));
            args.push("--fast");
            assert_eq!(text(pqx(cmd, root, &args)), expected, "{cmd} {n}");
        }
    }
    let data = json_lines(pqx(
        "cat",
        root,
        &["--fast", "-n", "2", "--format", "jsonl"],
    ));
    assert_eq!(
        data,
        [
            json!({"id":0}),
            json!({"id":1}),
            json!({"id":7}),
            json!({"id":8})
        ]
    );
}

#[test]
fn fast_skips_only_unvisited_partitions_and_never_truncates_full_exports() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_ids(&root.join("day=01/a.parquet"), &[1, 2, 3]);
    write_ids(&root.join("middle/region=X/a.parquet"), &[4]);
    write_ids(&root.join("z/day=03/a.parquet"), &[5, 6, 7]);
    for args in [
        &["-n", "1"][..],
        &["--no-count", "-n", "1"],
        &["--fast", "-n", "4"],
    ] {
        let bad = pqx("cat", root, args);
        assert!(!bad.status.success());
        assert!(String::from_utf8_lossy(&bad.stderr).contains("region=X"));
    }
    let rows = json_lines(pqx(
        "cat",
        root,
        &["--fast", "-n", "1", "--format", "jsonl"],
    ));
    assert_eq!(
        rows,
        [json!({"id":1,"day":"01"}), json!({"id":7,"day":"03"})]
    );
    assert!(!pqx("check", root, &[]).status.success());
    let file = root.join("out.csv");
    assert!(
        !pqx("cat", root, &["--fast", "-o", file.to_str().unwrap()])
            .status
            .success()
    );
    assert!(!file.exists());
    let saved = pqx(
        "cat",
        root,
        &["--fast", "-n", "1", "-o", file.to_str().unwrap()],
    );
    assert!(saved.status.success());
    assert_eq!(fs::read_to_string(file).unwrap(), "id,day\n1,01\n7,03\n");
}

#[test]
fn global_sampling_preserves_source_rows_across_files_and_groups() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_ids(&root.join("day=a/part.parquet"), &[0, 1, 2]);
    write_ids(&root.join("day=b/part.parquet"), &[]);
    write_ids(
        &root.join("day=c/part.parquet"),
        &(3..50).collect::<Vec<_>>(),
    );
    let output = root.join("sample.json");
    let saved = pqx(
        "cat",
        root,
        &[
            "--sample",
            "49",
            "--columns",
            "day,id",
            "-o",
            output.to_str().unwrap(),
        ],
    );
    assert!(saved.status.success(), "{saved:?}");
    assert!(String::from_utf8_lossy(&saved.stderr).contains("Rows: 49  Columns: 2"));
    let rows: Vec<Value> = serde_json::from_slice(&fs::read(output).unwrap()).unwrap();
    assert_eq!(rows.len(), 49);
    let ids: Vec<_> = rows.iter().map(|r| r["id"].as_i64().unwrap()).collect();
    assert!(ids.windows(2).all(|w| w[0] < w[1]));
    for (id, row) in ids.into_iter().zip(rows) {
        assert!((0..50).contains(&id));
        assert_eq!(row["day"], if id < 3 { "a" } else { "c" });
    }
    let parts = json_lines(pqx(
        "cat",
        root,
        &["--sample", "49", "--columns", "day", "--format", "jsonl"],
    ));
    assert_eq!(parts.len(), 49);
    let all = json_lines(pqx("cat", root, &["--sample", "51", "--format", "jsonl"]));
    assert_eq!(all.len(), 50);
    for arg in ["--all", "--fast", "--no-count", "--number=1"] {
        assert!(!pqx("cat", root, &["--sample", "1", arg]).status.success());
    }
    assert!(!pqx("cat", root, &["--sample", "0"]).status.success());
}
