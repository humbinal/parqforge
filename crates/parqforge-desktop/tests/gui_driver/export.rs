//! Exercise the real desktop export pipeline, including persisted output bytes.
use super::{Driver, write_batch};
use arrow::{
    array::{ArrayRef, Int64Array, StringArray},
    record_batch::RecordBatch,
};
use parquet::arrow::ArrowWriter;
use std::{
    fs::{self, File},
    path::Path,
    sync::Arc,
};

fn path(d: &mut Driver, file: &Path) {
    d.send("click id:export-path");
    d.send("key ctrl-a");
    d.send(&format!("type {}", file.display()));
    d.expect("id:export-path", "value", file.to_string_lossy());
}

fn finish(d: &mut Driver) {
    d.expect("id:export-success", "label", "导出完成");
    d.send("click id:export-finish");
    wait_closed(d);
}

fn wait_closed(d: &mut Driver) {
    for _ in 0..30 {
        if d.send("find role:dialog")["count"] == 0 {
            return;
        }
        d.send("wait 40");
    }
    panic!("dialog did not close");
}

fn open(d: &mut Driver, scope: &str) {
    d.send("key ctrl-e");
    d.expect("id:export-scope", "value", scope);
    d.send("wait 250");
}

fn data() -> RecordBatch {
    RecordBatch::try_from_iter([
        ("id", Arc::new(Int64Array::from(vec![2, 1, 3])) as ArrayRef),
        (
            "city",
            Arc::new(StringArray::from(vec!["Shanghai", "Tokyo", "Shenzhen"])) as ArrayRef,
        ),
        (
            "value",
            Arc::new(Int64Array::from(vec![Some(4), Some(5), None])) as ArrayRef,
        ),
    ])
    .unwrap()
}

#[test]
#[ignore = "needs a desktop and GPU"]
fn english_dark_export_in_small_window() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("input.parquet");
    write_batch(File::create(&file).unwrap(), data());
    let mut d = Driver::start_at_size(Some(&file), "640x420");
    d.expect("id:table-cell-1", "label", "2");
    d.send("key ctrl-,");
    d.expect("id:theme-dark", "role", "button");
    d.send("wait 250");
    d.send("click id:theme-dark");
    d.send("click id:lang-en");
    d.send("click id:teal");
    d.send("key escape");
    wait_closed(&mut d);
    open(&mut d, "Current file");
    d.send("click id:export-advanced");
    let comma = d.expect("id:export-comma", "label", "Comma");
    let scope = d.expect("id:export-scope", "value", "Current file");
    assert_eq!(comma["bounds"]["x"], scope["bounds"]["x"]);
    d.expect("id:export-bom", "checked", false);
    d.send("click id:export-fields");
    d.expect("id:export-picked", "label", "3 of 3 selected");
    d.send("click id:export-fields-close");
    d.expect("id:export-estimate", "label", "3 rows  ·  3 columns");
    d.send("click id:export-path");
    d.send("key ctrl-a");
    d.send("type invalid.parquet");
    d.send("click id:export-start");
    d.expect("id:export-error", "role", "status");
    // The validation message must not push the advanced options behind the path input.
    d.send("click id:export-bom");
    d.expect("id:export-bom", "checked", true);
    let output = dir.path().join("data.csv");
    path(&mut d, &output);
    d.send("click id:export-start");
    d.expect("id:export-success", "label", "Export complete");
    assert!(
        fs::read(output)
            .unwrap()
            .starts_with(b"\xef\xbb\xbfid,city,value\n")
    );
    d.send("click id:export-finish");
    wait_closed(&mut d);
    open(&mut d, "Current file");
    d.send("click id:export-advanced");
    d.expect("id:export-bom", "checked", true);
    d.send("quit");
}

#[test]
#[ignore = "needs a desktop and GPU"]
fn selection_csv_and_sorted_matches() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("input.parquet");
    write_batch(File::create(&file).unwrap(), data());
    let mut d = Driver::start(Some(&file));
    d.expect("id:table-cell-1", "label", "2");
    d.send("click id:table-cell-2");
    d.send("click id:table-cell-4294967299 mods=shift");
    #[cfg(not(target_os = "macos"))]
    {
        d.send("click role:menuitem id:menu nth=0");
        d.send("click role:menuitem id:3");
    }
    #[cfg(target_os = "macos")]
    d.send("key ctrl-e");
    d.expect("id:export-scope", "value", "所选区域");
    d.send("wait 250");
    d.expect("id:export-estimate", "label", "2 行  ·  2 列");
    d.send("click id:export-advanced");
    d.send("click id:export-semicolon");
    d.send("click id:export-header");
    d.expect("id:export-bom", "checked", false);
    d.send("click id:export-bom");
    d.expect("id:export-bom", "checked", true);
    let output = dir.path().join("selection.csv");
    path(&mut d, &output);
    d.send("click id:export-start");
    finish(&mut d);
    assert_eq!(
        fs::read_to_string(&output).unwrap(),
        "\u{feff}Shanghai;4\nTokyo;5\n"
    );

    d.send("click id:clear-selection");
    d.send("click id:icon-sort-1");
    d.expect("id:table-cell-1", "label", "3");
    d.send("key ctrl-f");
    d.send("type Sh");
    d.absent("id:table-cell-8589934593");
    open(&mut d, "当前页匹配结果");
    d.expect("id:export-estimate", "label", "2 行  ·  3 列");
    d.send("click id:export-json");
    d.send("click id:export-advanced");
    d.send("click id:export-indent");
    d.send("click id:export-fields");
    d.send("click id:export-fields-close");
    d.expect("id:export-estimate", "label", "2 行  ·  3 列");
    d.send("click id:export-fields");
    d.send("click id:export-search");
    d.send("type unknown");
    d.expect("id:export-all", "disabled", true);
    d.send("key escape");
    d.expect("id:export-estimate", "label", "2 行  ·  3 列");
    d.send("click id:export-fields");
    d.send("click id:export-none");
    d.send("click id:export-back");
    d.expect("id:export-start", "disabled", true);
    d.send("click id:export-fields");
    d.send("click id:export-search");
    d.send("type value");
    d.send("click id:export-invert");
    d.expect("id:export-picked", "label", "已选 1 / 3 列");
    d.send("click id:export-back");
    // Cancel must restore the last applied subset, even after bulk edits.
    for cancel in [
        "click id:export-fields-cancel",
        "click id:export-fields-close",
        "key escape",
    ] {
        d.send("click id:export-fields");
        d.send("click id:export-all");
        d.expect("id:export-picked", "label", "已选 3 / 3 列");
        d.send(cancel);
        d.expect("id:export-estimate", "label", "2 行  ·  1 列");
        d.expect("id:export-scope", "value", "当前页匹配结果");
    }
    let json = dir.path().join("matches.json");
    fs::write(&json, "old").unwrap();
    path(&mut d, &json);
    d.send("key enter");
    d.expect("id:export-return", "role", "button");
    d.send("click id:export-return");
    assert_eq!(fs::read_to_string(&json).unwrap(), "old");
    d.send("click id:export-start");
    d.expect("id:export-replace", "role", "button");
    d.send("click id:export-replace");
    finish(&mut d);
    let text = fs::read_to_string(json).unwrap();
    assert!(text.starts_with("[\n  {"), "{text}");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&text).unwrap(),
        serde_json::json!([{"value":null},{"value":4}])
    );
    d.send("click id:table-cell-0");
    d.menu("id:table-cell-1", 6);
    d.expect("id:export-scope", "value", "所选行");
    d.send("wait 200");
    assert!(
        d.send("find id:export-path")["elements"][0]["value"]
            .as_str()
            .unwrap()
            .ends_with(".json")
    );
    d.send("click id:export-jsonl");
    let lines = dir.path().join("row.jsonl");
    path(&mut d, &lines);
    d.send("click id:export-start");
    finish(&mut d);
    assert_eq!(
        fs::read_to_string(lines).unwrap(),
        "{\"id\":3,\"city\":\"Shenzhen\",\"value\":null}\n"
    );
    d.send("quit");
}

#[test]
#[ignore = "needs a desktop and GPU"]
fn dataset_scopes_and_copy_notifications() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..2 {
        let part = dir.path().join(format!("day={i}"));
        fs::create_dir(&part).unwrap();
        write_batch(
            File::create(part.join(format!("{i}.parquet"))).unwrap(),
            data(),
        );
    }
    let mut d = Driver::start(Some(dir.path()));
    d.expect("id:table-cell-1", "label", "2");
    d.send("click role:treeitem label:0.parquet");
    for (focus, expected) in [
        ("", "已复制路径"),
        ("click id:table-cell-1", "已复制单元格值"),
        ("key shift-right", "已复制"),
        ("", "已复制"),
    ] {
        if !focus.is_empty() {
            d.send(focus);
        }
        d.send("key ctrl-c");
        d.expect("id:copy-notice", "label", expected);
        assert_eq!(d.send("find id:copy-notice")["count"], 1);
    }
    // After the entrance animation, the text sits just right of the centered icon and text pair.
    d.send("wait 350");
    let note = d.expect("id:copy-notice", "label", "已复制");
    let bounds = &note["bounds"];
    let center = bounds["x"].as_f64().unwrap() + bounds["width"].as_f64().unwrap() / 2.;
    assert!((center - 640.).abs() < 20., "{bounds}");
    assert!(
        (38.0..60.0).contains(&bounds["y"].as_f64().unwrap()),
        "{bounds}"
    );
    d.send("click id:tab.schema");
    open(&mut d, "当前文件");
    d.send("click id:export-scope");
    d.send("click role:listitem label:整个数据集");
    d.expect("id:export-estimate", "label", "全部行  ·  4 列");
    d.send("click id:export-jsonl");
    let output = dir.path().join("dataset.jsonl");
    path(&mut d, &output);
    d.send("click id:export-start");
    finish(&mut d);
    let text = fs::read_to_string(&output).unwrap();
    let rows: Vec<serde_json::Value> = text
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[0]["day"], "0");
    assert_eq!(rows[5]["day"], "1");
    d.send("click role:treeitem nth=2");
    d.expect("id:table-cell-12884901889", "label", "day");
    d.send("click id:tab.metadata");
    open(&mut d, "当前分区");
    d.expect("id:export-estimate", "label", "3 行  ·  4 列");
    path(&mut d, &dir.path().join("source.parquet"));
    d.send("click id:export-start");
    d.expect("id:export-error", "role", "status");
    // The preview still exists, but a new full read must report the bad file.
    fs::write(dir.path().join("day=1/1.parquet"), "bad footer").unwrap();
    path(&mut d, &output);
    d.send("click id:export-start");
    d.expect("id:export-replace", "role", "button");
    d.send("click id:export-replace");
    let error = d.expect("id:export-error", "role", "status");
    assert!(error["label"].as_str().unwrap().contains("1.parquet"));
    assert_eq!(fs::read_to_string(output).unwrap(), text);
    d.send("click id:export-dismiss");
    d.absent("id:copy-notice");
    d.send("quit");
}

#[test]
#[ignore = "needs a desktop and GPU"]
fn cancellation_preserves_destination() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("large.parquet");
    let chunk = RecordBatch::try_from_iter([
        (
            "id",
            Arc::new(Int64Array::from_iter_values(0..10_000)) as ArrayRef,
        ),
        (
            "payload",
            Arc::new(StringArray::from(vec!["a".repeat(128); 10_000])) as ArrayRef,
        ),
    ])
    .unwrap();
    let mut writer =
        ArrowWriter::try_new(File::create(&file).unwrap(), chunk.schema(), None).unwrap();
    for _ in 0..120 {
        writer.write(&chunk).unwrap();
        writer.flush().unwrap();
    }
    writer.close().unwrap();
    let mut d = Driver::start(Some(&file));
    d.expect("id:table-cell-1", "role", "gridcell");
    open(&mut d, "当前文件");
    d.expect("id:export-estimate", "label", "1,200,000 行  ·  2 列");
    let path_out = dir.path().join("preserved.csv");
    fs::write(&path_out, "original").unwrap();
    path(&mut d, &path_out);
    d.send("click id:export-start");
    d.expect("id:export-replace", "role", "button");
    d.send("click id:export-replace");
    d.expect("id:export-stop", "role", "button");
    d.send("click id:export-stop");
    d.expect("id:export-start", "role", "button");
    assert_eq!(fs::read_to_string(path_out).unwrap(), "original");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);

    // Export one column across all twelve preview pages.
    d.send("click id:export-fields");
    d.send("click role:checkbox label:payload");
    d.expect("id:export-picked", "label", "已选 1 / 2 列");
    d.send("click id:export-back");
    let ids = dir.path().join("ids.csv");
    path(&mut d, &ids);
    d.send("click id:export-start");
    finish(&mut d);
    let csv = fs::read_to_string(ids).unwrap();
    assert!(csv.starts_with("id\n0\n1\n"));
    assert_eq!(csv.lines().count(), 1_200_001);
    assert!(csv.ends_with("9999\n"));
    d.send("quit");
}
