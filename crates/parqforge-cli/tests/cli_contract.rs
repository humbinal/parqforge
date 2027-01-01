mod common;
use common::{json_lines, pqx, text, write_ids, write_rows};
use std::{fs, sync::Arc};

use arrow::{
    array::{
        ArrayRef, Date32Array, Float64Array, Int64Array, ListArray, ListBuilder, MapBuilder,
        StringArray, StringBuilder, StructArray,
    },
    datatypes::Date32Type,
};
use serde_json::{Value, json};

#[test]
fn tail_crossing_partitions_keeps_later_files_even_when_first_file_is_large() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write_ids(&root.join("day=a/x.parquet"), &(0..12).collect::<Vec<_>>());
    write_ids(&root.join("day=b/x.parquet"), &[]);
    write_ids(&root.join("day=c/x.parquet"), &[12, 13]);
    for mode in [None, Some("--fast"), Some("--no-count")] {
        for cmd in ["tail", "cat"] {
            let mut opts = vec!["-n", "5", "--format", "jsonl"];
            opts.extend(mode);
            let rows = json_lines(pqx(cmd, root, &opts));
            let expected: Vec<_> = (0..14)
                .filter(|&id| id >= 9 || cmd == "cat" && id < 5)
                .map(|id| json!({"id":id,"day":if id<12 {"a"} else {"c"}}))
                .collect();
            assert_eq!(rows, expected, "{cmd} {mode:?}");
        }
    }
}

#[test]
fn invalid_dates_do_not_replace_previous_exports_even_inside_lists() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("bad.parquet");
    let dates: [ArrayRef; 2] = [
        Arc::new(Date32Array::from(vec![0, i32::MAX])),
        Arc::new(ListArray::from_iter_primitive::<Date32Type, _, _>([
            Some(vec![Some(0)]),
            Some(vec![Some(i32::MAX)]),
        ])),
    ];
    for date in dates {
        write_rows(&input, vec![("when", date)]);
        for ext in ["csv", "json", "jsonl"] {
            let path = dir.path().join(format!("out.{ext}"));
            fs::write(&path, "old").unwrap();
            let result = pqx("cat", &input, &["--force", "-o", path.to_str().unwrap()]);
            assert_eq!(result.status.code(), Some(1));
            let err = String::from_utf8_lossy(&result.stderr);
            for token in ["bad.parquet", "when", "output row 2"] {
                assert!(err.contains(token), "{err}");
            }
            assert_eq!(fs::read(&path).unwrap(), b"old");
        }
    }
}

#[test]
fn csv_complex_cells_roundtrip_as_json() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("list.parquet");
    let mut list = ListBuilder::new(StringBuilder::new());
    let values = vec![
        json!([]),
        json!([null]),
        json!([""]),
        json!(["a, b"]),
        json!(["a", "b"]),
    ];
    for row in &values {
        for item in row.as_array().unwrap() {
            list.values().append_option(item.as_str());
        }
        list.append(true);
    }
    write_rows(&input, vec![("items", Arc::new(list.finish()))]);
    let csv = text(pqx("cat", &input, &["--format", "csv"]));
    let parsed: Vec<Value> = csv::Reader::from_reader(csv.as_bytes())
        .records()
        .map(|r| serde_json::from_str(&r.unwrap()[0]).unwrap())
        .collect();
    assert_eq!(parsed, values);
    let table = text(pqx("cat", &input, &[]));
    assert!(table.contains("[\"\"]") && table.contains("[null]"));
}

#[test]
fn json_refuses_non_finite_numbers_but_projection_and_csv_still_work() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("values.parquet");
    write_rows(
        &input,
        vec![
            (
                "n",
                Arc::new(Float64Array::from(vec![
                    f64::NAN,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                ])),
            ),
            ("id", Arc::new(Int64Array::from(vec![1, 2, 3]))),
        ],
    );
    for format in ["json", "jsonl"] {
        let out = pqx("tail", &input, &["--format", format]);
        assert_eq!(out.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&out.stderr).contains("non-finite"));
    }
    assert!(text(pqx("cat", &input, &["--format", "csv"])).contains("NaN"));
    assert_eq!(
        json_lines(pqx(
            "head",
            &input,
            &["--format", "jsonl", "--columns", "id"]
        ))
        .len(),
        3
    );
}

#[test]
fn data_commands_reject_repeated_partition_keys() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let input = root.join("day=01/day=02/x.parquet");
    write_ids(&input, &[0]);
    for cmd in ["check", "head", "tail", "cat"] {
        let out = pqx(cmd, root, &[]);
        assert!(String::from_utf8_lossy(&out.stderr).contains("duplicate partition keys"));
        assert_eq!(out.status.code(), Some(1));
    }
}

#[test]
fn repeated_struct_fields_include_the_parent_in_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("duplicate.parquet");
    let array = Arc::new(Int64Array::from(vec![1])) as ArrayRef;
    let field = Arc::new(arrow::datatypes::Field::new(
        "id",
        arrow::datatypes::DataType::Int64,
        false,
    ));
    let nested = StructArray::from(vec![(field.clone(), array.clone()), (field, array)]);
    write_rows(&input, vec![("s", Arc::new(nested))]);
    for cmd in ["check", "cat"] {
        let out = pqx(cmd, &input, &[]);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            err.contains("s.id") && !err.contains("separate datasets"),
            "{err}"
        );
    }
}

#[test]
fn structured_exports_reject_duplicate_map_keys() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("map.parquet");
    let mut map = MapBuilder::new(None, StringBuilder::new(), StringBuilder::new());
    for v in ["one", "two"] {
        map.keys().append_value("A");
        map.values().append_value(v);
    }
    map.append(true).unwrap();
    write_rows(&input, vec![("m", Arc::new(map.finish()))]);
    for format in ["json", "jsonl", "csv"] {
        let out = pqx("cat", &input, &["--format", format]);
        assert!(String::from_utf8_lossy(&out.stderr).contains("duplicate map key"));
    }
}

#[test]
fn exact_columns_and_table_escaping_leave_structured_values_alone() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("columns.parquet");
    let col = || Arc::new(StringArray::from(vec!["a\tb\r\nc", "null", ""])) as ArrayRef;
    write_rows(
        &input,
        vec![("x,y", col()), (" z", col()), ("x", col()), ("y", col())],
    );
    let rows = json_lines(pqx(
        "head",
        &input,
        &["--column", "x,y", "--column", " z", "--format", "jsonl"],
    ));
    assert_eq!(rows[0], json!({"x,y":"a\tb\r\nc"," z":"a\tb\r\nc"}));
    let table = text(pqx("head", &input, &["--columns", "x, y"]));
    for token in ["a\\tb\\r\\nc", "\"null\"", "\"\""] {
        assert!(table.contains(token), "{table}");
    }
    assert!(!table.contains("x,y"));
}

#[test]
fn argument_conflicts_have_consistent_exit_codes_before_opening_the_input() {
    let dir = tempfile::tempdir().unwrap();
    for flags in [
        &["--fast", "-o", "test.csv"][..],
        &["--all", "--no-count"],
        &["--force", "-o", "-"],
        &["--no-count", "-o", "test.csv"],
        &["--column", "x", "--columns", "y"],
        &["-o", "file.unknown"],
    ] {
        let result = pqx("cat", dir.path().join("missing"), flags);
        assert_eq!(result.status.code(), Some(2), "{flags:?}");
        assert!(result.stdout.is_empty());
    }
}

#[test]
fn file_receipts_are_separate_from_preview_summaries() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("values.parquet");
    write_ids(&file, &[1, 2, 3, 4, 5, 6]);
    let target = dir.path().join("preview.txt");
    assert!(text(pqx("cat", &file, &["-n", "2"])).contains("[4 of 6 rows shown x 1 column]"));
    for args in [["-n", "2"], ["--sample", "4"]] {
        let out = pqx(
            "cat",
            &file,
            &[args[0], args[1], "-o", target.to_str().unwrap(), "--force"],
        );
        assert!(out.status.success() && out.stdout.is_empty());
        let content = fs::read_to_string(&target).unwrap();
        assert_eq!(
            content.lines().filter(|row| row.starts_with('|')).count(),
            5
        );
        assert!(!content.contains("rows") && !content.contains('…'));
        let msg = String::from_utf8(out.stderr).unwrap();
        assert!(
            msg.starts_with(&format!(
                "File: {}\nRows: 4  Columns: 1  Size: ",
                target.display()
            )),
            "{msg}"
        );
    }
}

#[test]
fn completions_use_the_same_file_receipt_and_stdout_convention() {
    let dir = tempfile::tempdir().unwrap();
    let shell = "zsh";
    assert_eq!(
        text(pqx("completions", shell, &[])),
        text(pqx("completions", shell, &["-o", "-"]))
    );
    let out = pqx("completions", shell, &["-o", dir.path().to_str().unwrap()]);
    let message = String::from_utf8(out.stderr).unwrap();
    assert!(message.starts_with(&format!(
        "File: {}\nSize: ",
        dir.path().join("_pqx").display()
    )));
}

#[test]
fn tree_can_diagnose_inconsistent_layouts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let txt = root.join("notes.txt");
    fs::write(&txt, "").unwrap();
    assert_eq!(pqx("tree", &txt, &[]).status.code(), Some(1));
    write_ids(&root.join("x=a/a.PARQUET"), &[1]);
    write_ids(&root.join("y=b/b.parquet"), &[2]);
    let tree = text(pqx("tree", root, &[]));
    assert!(tree.contains("a.PARQUET") && tree.contains("b.parquet"));
}

#[test]
fn metadata_pipes_close_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let wide = root.join("wide.parquet");
    let names: Vec<_> = (0..512).map(|i| format!("field{i}")).collect();
    write_rows(
        &wide,
        names
            .iter()
            .map(|name| {
                (
                    name.as_str(),
                    Arc::new(Int64Array::from(vec![1])) as ArrayRef,
                )
            })
            .collect(),
    );
    for i in 0..256 {
        fs::write(root.join(format!("{i:04}-{}.parquet", "x".repeat(64))), "").unwrap();
    }
    common::close_pipe("inspect", &wide, &["--format", "json"], 1);
    common::close_pipe("tree", root, &[], 1);
}

#[test]
fn check_detects_parquet_semantics_even_with_the_same_arrow_storage() {
    use parquet::{file::writer::SerializedFileWriter, schema::parser::parse_message_type};
    let dir = tempfile::tempdir().unwrap();
    for (i, annotation) in ["(UUID)", ""].iter().enumerate() {
        let schema = parse_message_type(&format!(
            "message t {{ OPTIONAL FIXED_LEN_BYTE_ARRAY(16) id {annotation}; }}"
        ))
        .unwrap();
        let file = fs::File::create(dir.path().join(format!("{i}.parquet"))).unwrap();
        SerializedFileWriter::new(file, Arc::new(schema), Default::default())
            .unwrap()
            .close()
            .unwrap();
    }
    let out = pqx("check", dir.path(), &[]);
    let message = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{message}");
    for token in ["uuid", "bytes(16)", "FixedSizeBinary(16)", "1.parquet"] {
        assert!(message.contains(token), "{message}");
    }
    let inspect = text(pqx("inspect", dir.path(), &["--format", "table"]));
    assert_eq!(
        inspect,
        text(pqx("inspect", dir.path(), &["--format", "text"]))
    );
}

#[test]
fn long_column_headings_remain_distinct_when_clipped() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("long.parquet");
    let values = Arc::new(Int64Array::from(vec![1]));
    write_rows(
        &input,
        vec![("prefix_one", values.clone()), ("prefix_two", values)],
    );
    let out = text(pqx("head", &input, &["--max-colwidth", "7"]));
    assert!(out.contains("pref…#1") && out.contains("pref…#2"), "{out}");
}
