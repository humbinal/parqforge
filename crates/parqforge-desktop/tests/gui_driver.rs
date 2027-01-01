//! Run explicitly with a desktop session. Release automation requires explicit opt-in.
#![cfg(all(
    feature = "gui-driver",
    any(debug_assertions, feature = "gui-driver-release")
))]
use arrow::{
    array::{ArrayRef, Int64Array, StringArray},
    record_batch::RecordBatch,
};
use parquet::arrow::ArrowWriter;
use std::{fs::File, sync::Arc};
#[path = "gui_driver/export.rs"]
mod export;
mod support;
use support::Driver;

fn write_batch(file: File, batch: RecordBatch) {
    let mut writer = ArrowWriter::try_new(file, batch.schema(), None).unwrap();
    writer.write(&batch).unwrap();
    writer.close().unwrap();
}

fn check_field_copy(d: &mut Driver) {
    d.send("click id:tab.schema");
    d.expect("id:table-cell-1", "label", "id");
    d.expect("id:table-cell-4294967297", "label", "value");
    // The single-line filter strips tabs on paste. Unit tests check the exact TSV.
    for (action, expected) in [
        ("cell", "value"),
        ("ctrl-c", "int64"),
        ("range", "idint64"),
        ("range-headers", "字段类型 idint64 valueint64"),
        ("row", "idint64"),
        ("all", "字段类型可空来源编码"),
        ("menu-all", "字段类型可空来源编码"),
        ("select-all", "idint64"),
        ("ctrl-shift-c", "字段类型可空来源编码"),
    ] {
        match action {
            "cell" => d.menu("id:table-cell-4294967297", 0),
            "range" => {
                d.send("click id:table-cell-1");
                d.send("click id:table-cell-4294967298 mods=shift");
                d.send("key ctrl-c");
            }
            "range-headers" => {
                d.expect(
                    "id:status-selection",
                    "label",
                    "已选择 2 行 × 2 列 · 4 个单元格",
                );
                d.send("click id:table-cell-1 right");
                d.expect("role:menuitem id:0", "label", "复制所选区域");
                d.send("click role:menuitem id:1");
            }
            "row" => {
                // Right-clicking outside the rectangle targets the clicked cell.
                d.menu("id:table-cell-3", 1);
            }
            "menu-all" => d.menu("id:table-cell-1", 4),
            "select-all" => {
                d.send("click id:table-cell-0");
                d.send("key ctrl-a");
                d.expect("id:status-selection", "label", "已选择 2 行");
                d.send("key ctrl-c");
            }
            "all" => {
                d.send("click id:copy-schema");
            }
            key => {
                d.send("click id:table-cell-2");
                d.expect("id:status-selection", "label", "第 1 行 · 类型");
                d.send(&format!("key {key}"));
            }
        }
        d.send("click id:partition-filter");
        d.send("key ctrl-v");
        d.send("wait 100");
        let pasted = d.send("find id:partition-filter");
        let text = pasted["elements"][0]["value"].as_str().unwrap();
        assert!(text.starts_with(expected), "{action}: {text:?}");
        if action == "range" {
            assert_eq!(text, "idint64 valueint64");
        } else if matches!(action, "all" | "menu-all" | "select-all") {
            assert!(text.contains("valueint64"));
        }
        d.send("key ctrl-a");
        d.send("key backspace");
    }
    d.send("click id:tab.data");
}

fn check_data_range(d: &mut Driver) {
    let label = "已选择 2 行 × 2 列 · 4 个单元格";
    d.absent("id:close-inspector");
    d.send("click id:toggle-inspector");
    d.expect("id:close-inspector", "role", "button");
    d.send("click id:table-cell-1");
    d.expect(
        "role:multilinetextinput within=inspector-value",
        "value",
        "0",
    );
    d.send("key shift-right");
    d.send("key shift-down");
    d.expect("id:status-selection", "label", label);
    d.expect("id:selection-summary", "label", label);
    d.absent("role:multilinetextinput within=inspector-value");
    d.send("key shift-f10");
    d.expect("role:menuitem id:0", "label", "复制所选区域");
    d.send("key escape");
    d.expect("id:table-cell-1", "selected", true);
    for (action, expected) in [
        ("key ctrl-shift-c", "idvalue 0100 1101"),
        ("click id:copy-selection", "0100 1101"),
    ] {
        d.send(action);
        d.send("click id:partition-filter");
        d.send("key ctrl-v");
        d.expect("id:partition-filter", "value", expected);
        d.send("key ctrl-a");
        d.send("key backspace");
        d.expect("id:status-selection", "label", label);
    }
    d.menu("id:table-cell-1", 2);
    d.send("click id:partition-filter");
    d.send("key ctrl-v");
    d.send("wait 100");
    let pasted = d.send("find id:partition-filter");
    let json: serde_json::Value =
        serde_json::from_str(pasted["elements"][0]["value"].as_str().unwrap()).unwrap();
    assert_eq!(
        json,
        serde_json::json!([{"id":0,"value":100},{"id":1,"value":101}])
    );
    d.send("key ctrl-a");
    d.send("key backspace");
    d.send("click id:table-cell-0");
    d.expect("id:selection-summary", "label", "已选择 1 行");
    d.send("click id:tab.schema");
    d.send("click id:table-cell-2");
    d.expect(
        "role:multilinetextinput within=inspector-value",
        "value",
        "int64",
    );
    d.send("drag id:table-cell-1 id:table-cell-4294967298 steps=8 duration=200");
    d.expect("id:selection-summary", "label", label);
    d.send("click id:col-header-0");
    d.expect("id:status-selection", "label", "未选择单元格");
    d.absent("id:selection-summary");
    d.send("click id:tab.data");
    d.expect("id:selection-summary", "label", "已选择 1 行");
    d.expect("id:clear-selection", "label", "取消选择");
    d.send("click id:col-header-0");
    d.expect("id:status-selection", "label", "未选择单元格");
    d.absent("id:selection-summary");
    d.send("click id:table-cell-1");
    d.expect(
        "role:multilinetextinput within=inspector-value",
        "value",
        "0",
    );
    d.send("click id:clear-selection");
    d.absent("role:multilinetextinput within=inspector-value");
    d.send("click id:clear-selection");
    d.expect("id:status-selection", "label", "未选择单元格");
    d.send("click id:close-inspector");
}

#[cfg(not(target_os = "macos"))]
#[test]
#[ignore = "needs a desktop and GPU"]
fn welcome_menus() {
    let mut d = Driver::start(None);
    d.check_title_menus();
    d.send("click role:menuitem id:menu nth=1");
    d.expect("role:menuitem id:0", "disabled", true);
    d.send("key escape");
    d.send("key ctrl-f");
    d.absent("id:preview-search");
    d.send("key f10");
    d.send("key enter");
    d.expect("role:menuitem id:3", "disabled", true);
    d.expect("role:menuitem id:6", "role", "menuitem");
    d.send("key escape");
    d.absent("role:menu");
    d.send("quit");
}

#[test]
#[ignore = "requires the GPUI Kit desktop driver"]
fn partition_preview() {
    let dir = tempfile::tempdir().unwrap();
    for (i, folder) in ["day=0/region=a", "day=0/region=b", "day=1/region=a"]
        .into_iter()
        .enumerate()
    {
        let path = dir.path().join(folder);
        std::fs::create_dir_all(&path).unwrap();
        let file = File::create(path.join(format!("{i}.parquet"))).unwrap();
        let mut columns = [
            ("id", Arc::new(Int64Array::from(vec![i as i64])) as ArrayRef),
            (
                "value",
                Arc::new(Int64Array::from(vec![100 + i as i64])) as ArrayRef,
            ),
        ];
        if i == 1 {
            columns.reverse();
        }
        let batch = RecordBatch::try_from_iter(columns).unwrap();
        write_batch(file, batch);
    }
    let broken = dir.path().join("day=2/region=c");
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(broken.join("broken.parquet"), b"invalid").unwrap();
    let mut d = Driver::start(Some(dir.path()));
    let cell = "id:table-cell-1";
    d.expect(cell, "label", "0");
    assert_eq!(
        d.send("find role:treeitem label:0.parquet")["elements"][0]["selected"],
        true
    );
    d.absent("id:table-cell-4294967297");
    d.absent("id:table-cell-3");
    d.absent("role:treeitem label:1.parquet");
    d.absent("id:toggle-node-4");
    check_field_copy(&mut d);
    d.absent("role:treeitem label:1.parquet");
    d.send("click id:toggle-node-3");
    d.absent("role:treeitem label:2.parquet");
    d.send("click id:toggle-node-4");
    d.expect("role:treeitem label:2.parquet", "label", "2.parquet");
    d.send("click id:toggle-node-2");
    d.expect("role:treeitem label:1.parquet", "label", "1.parquet");
    d.send("click role:treeitem id:0");
    d.expect("id:table-cell-4294967297", "label", "1");
    assert_eq!(
        d.send("find role:treeitem id:0")["elements"][0]["selected"],
        true
    );
    d.expect("id:table-cell-4294967298", "label", "101");
    d.expect("id:table-cell-4294967300", "label", "b");
    check_data_range(&mut d);
    d.absent("id:table-cell-8589934593");
    d.send("click id:toggle-node-2");
    assert_eq!(d.send("find id:preview-loading")["count"], 0);
    assert_eq!(
        d.send("find role:treeitem id:0")["elements"][0]["selected"],
        true
    );
    d.absent("role:treeitem label:1.parquet");
    d.send("click role:treeitem id:3");
    d.expect(cell, "label", "101");
    d.expect("id:table-cell-4", "label", "b");
    d.absent("role:treeitem label:1.parquet");
    d.send("click id:toggle-node-2");
    d.send("click role:treeitem id:0");
    d.send("click role:treeitem label:2.parquet");
    d.expect(cell, "label", "2");
    d.absent("id:table-cell-3");
    d.send("click id:all-data");
    d.expect("id:copy-error", "role", "button");
    d.expect("id:find", "disabled", true);
    d.send("click role:menuitem id:menu nth=1");
    d.expect("role:menuitem id:0", "disabled", true);
    d.send("key escape");
    d.send("click role:treeitem label:2.parquet");
    d.expect(cell, "label", "2");
    d.send("click id:toggle-node-5");
    d.send("click id:toggle-node-6");
    d.send("click role:treeitem label:broken.parquet");
    d.expect("id:copy-error", "role", "button");
    d.expect("id:find", "disabled", true);
    d.send("click role:menuitem id:menu nth=1");
    d.expect("role:menuitem id:0", "disabled", true);
    d.send("key escape");
    d.send("click role:treeitem label:0.parquet");
    d.expect(cell, "label", "0");
    d.send("quit");
}

#[test]
#[ignore = "requires the GPUI Kit desktop driver"]
fn partition_selection() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..3 {
        let folder = dir.path().join(format!("day={}", i / 2));
        std::fs::create_dir_all(&folder).unwrap();
        let file = File::create(folder.join(format!("part-{i}.parquet"))).unwrap();
        let batch = RecordBatch::try_from_iter([(
            "id",
            Arc::new(Int64Array::from(vec![i as i64])) as ArrayRef,
        )])
        .unwrap();
        write_batch(file, batch);
    }
    let mut d = Driver::start(Some(dir.path()));
    let count = "id:partition-count";
    let cell = "id:table-cell-1";
    d.expect(cell, "label", "0");
    assert_eq!(
        d.send("find role:treeitem label:part-0.parquet")["elements"][0]["selected"],
        true
    );
    d.absent("id:table-cell-4294967297");
    d.send("click id:partition-filter");
    d.send("key tab");
    d.expect("id:toggle-partition-expansion", "focused", true);
    d.send("key tab");
    d.send("key down");
    d.expect("role:treeitem label:part-1.parquet", "selected", true);
    d.expect(cell, "label", "0");
    d.send("key enter");
    d.expect(cell, "label", "1");
    d.send("key home");
    d.send("key enter");
    d.expect("id:table-cell-4294967297", "label", "1");
    d.send("key tab");
    d.expect("id:find", "focused", true);
    d.send("key end");
    d.expect("id:toggle-inspector", "focused", true);
    d.send("key home");
    d.expect("id:find", "focused", true);
    d.send("key shift-tab");
    d.send("key end");
    d.send("key right");
    d.send("key end");
    d.expect("role:treeitem label:part-2.parquet", "selected", true);
    d.send("key enter");
    d.expect(cell, "label", "2");
    d.send("click id:toggle-partition-expansion");
    d.send("click id:all-data");
    d.expect("id:table-cell-8589934593", "label", "2");
    d.absent("id:preview-loading");
    d.expect("id:table-cell-8589934594", "label", "1");
    d.send("click id:toggle-partition-expansion");
    d.send("click id:partition-filter");
    d.send("type part-2");
    d.absent("role:treeitem label:part-0.parquet");
    d.expect("id:all-data", "label", "全部数据");
    d.expect("id:table-cell-8589934593", "label", "2");
    d.send("key ctrl-a");
    d.send("key backspace");
    d.send("click role:treeitem label:part-0.parquet");
    d.expect(cell, "label", "0");
    d.absent("id:table-cell-4294967297");
    d.send("click role:treeitem label:part-1.parquet mods=ctrl");
    d.expect(count, "label", "已选 2 个文件");
    d.expect(cell, "label", "0");
    d.send("click role:treeitem label:part-1.parquet mods=ctrl");
    d.send("click role:treeitem label:part-0.parquet");
    d.send("click role:treeitem label:part-2.parquet mods=shift");
    d.expect(count, "label", "已选 3 个文件");
    d.expect(cell, "label", "0");
    d.menu("role:treeitem label:part-1.parquet", 1);
    d.expect(count, "label", "已选 3 个文件");
    d.send("click id:partition-filter");
    d.send("key ctrl-v");
    let paths = (0..3)
        .map(|i| {
            std::path::PathBuf::from(format!("day={}", i / 2))
                .join(format!("part-{i}.parquet"))
                .display()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join(" ");
    d.expect("id:partition-filter", "value", &paths);
    d.send("key ctrl-a");
    d.send("type part-2");
    d.absent("role:treeitem label:part-1.parquet");
    d.send("click role:treeitem label:part-2.parquet");
    d.expect(cell, "label", "2");
    d.send("click id:partition-filter");
    d.send("key ctrl-a");
    d.send("key backspace");
    d.send("click id:toggle-partition-expansion");
    d.absent("role:treeitem label:part-2.parquet");
    d.send("click id:toggle-partition-expansion");
    d.expect(
        "role:treeitem label:part-2.parquet",
        "label",
        "part-2.parquet",
    );
    d.send("quit");
}

#[test]
#[ignore = "needs a desktop and GPU"]
fn preview_interactions() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("driver.parquet");
    let long = "上海 parquet <> **raw**  ".repeat(600) + "tail-sentinel";
    let batch = RecordBatch::try_from_iter([
        (
            "number",
            Arc::new(Int64Array::from(vec![2, 10, 1, 4, 3])) as ArrayRef,
        ),
        (
            "name",
            Arc::new(StringArray::from(vec![
                "row-1", "row-10", "Row-1", "row-1", &long,
            ])) as ArrayRef,
        ),
        (
            "group",
            Arc::new(StringArray::from(vec!["B", "A", "B", "A", "B"])) as ArrayRef,
        ),
    ])
    .unwrap();
    write_batch(File::create(&file).unwrap(), batch);
    let mut d = Driver::start(Some(&file));
    let inspector = "role:multilinetextinput within=inspector-value";
    d.expect("id:table-cell-2", "label", "row-1");
    #[cfg(not(target_os = "macos"))]
    {
        d.check_title_menus();
        d.send("click role:menuitem id:menu nth=1");
        d.expect("role:menuitem id:0", "role", "menuitem");
        d.send("click role:menuitem id:0");
        d.expect("id:preview-search", "role", "textinput");
        d.send("type row");
        d.expect("id:preview-search", "value", "row");
        d.send("key escape");
        d.absent("id:preview-search");
    }
    d.absent("id:close-inspector");
    d.send("click id:table-cell-2");
    d.absent("id:close-inspector");
    d.send("click id:toggle-inspector");
    d.expect(inspector, "value", "row-1");
    d.send("click id:close-inspector");
    d.absent("id:close-inspector");
    d.send("click id:table-cell-0 count=2");
    d.absent("id:close-inspector");
    d.send("click id:table-cell-4294967298 count=2");
    d.expect(inspector, "value", "row-10");
    d.send("click id:table-cell-2 count=2");
    d.expect(inspector, "value", "row-1");
    d.send("click id:table-cell-0");
    d.expect("id:status-selection", "label", "已选择 1 行");
    d.send("click id:table-cell-4294967296 mods=ctrl");
    d.expect("id:status-selection", "label", "已选择 2 行");
    d.send("click id:table-cell-12884901888 mods=shift");
    d.expect("id:status-selection", "label", "已选择 3 行");
    d.send("click id:table-cell-4294967297 right");
    d.expect("role:menuitem id:0", "label", "复制所选行");
    d.send("key escape");
    d.send("key shift-f10");
    d.expect("role:menuitem id:0", "role", "menuitem");
    d.send("key escape");
    d.send("key ctrl-a");
    d.expect("id:status-selection", "label", "已选择 5 行");
    d.send("key escape");
    d.expect("id:status-selection", "label", "未选择单元格");
    d.send("click id:table-cell-2");
    d.expect(inspector, "value", "row-1");
    d.send("key ctrl-a");
    d.expect("id:status-selection", "label", "已选择 5 行");
    d.send("key escape");
    d.send("click id:table-cell-2");
    d.send("key shift-f10");
    d.expect("role:menuitem id:0", "label", "复制单元格值");
    d.send("key escape");
    d.send("key ctrl-end");
    d.expect(inspector, "value", "B");
    d.send("key ctrl-home");
    d.expect(inspector, "value", "2");
    d.send("key end");
    d.expect(inspector, "value", "B");
    d.send("key home");
    d.expect(inspector, "value", "2");
    d.send("key left");
    d.expect(inspector, "value", "2");
    d.send("click id:table-cell-17179869186");
    let field = d.expect(inspector, "value", &long);
    assert!(field["bounds"]["height"].as_f64().unwrap() < 650.);
    let details = d.expect("id:show-type-details", "role", "button");
    let bottom =
        field["bounds"]["y"].as_f64().unwrap() + field["bounds"]["height"].as_f64().unwrap();
    assert!(bottom <= details["bounds"]["y"].as_f64().unwrap());
    d.send("scroll role:multilinetextinput within=inspector-value 0 -500 pixels");
    d.send("wait 100");
    assert_eq!(
        d.expect("id:show-type-details", "role", "button")["bounds"],
        details["bounds"]
    );
    d.send("click role:multilinetextinput within=inspector-value");
    d.send("type invalid");
    d.expect(inspector, "value", &long);
    d.send("key ctrl-f");
    d.expect("id:preview-search", "role", "textinput");
    d.send("type tail-sentinel");
    d.send("key enter");
    d.expect(inspector, "value", &long);
    d.expect("id:table-cell-1", "label", "3");
    d.absent("id:table-cell-4294967297");
    d.send("click id:preview-search");
    d.send("key ctrl-a");
    d.send("type obsolete");
    d.send("key ctrl-a");
    d.send("type row-1");
    d.send("key enter");
    d.expect(inspector, "value", "row-1");
    d.send("click id:find-next");
    d.expect(inspector, "value", "row-10");
    d.send("click id:find-prev");
    d.expect(inspector, "value", "row-1");
    d.send("click id:find-word");
    d.absent("label:row-10");
    d.expect("label:Row-1", "role", "gridcell");
    d.send("click id:find-case");
    d.absent("label:Row-1");
    d.send("click id:find-close");
    d.absent("id:preview-search");
    d.send("click id:table-cell-0");
    d.send("click id:table-cell-4294967296 mods=ctrl");
    d.send("click id:icon-sort-1");
    d.expect("id:table-cell-1", "label", "10");
    d.expect("id:status-selection", "label", "已选择 2 行");
    d.send("key ctrl-f");
    d.send("type row-10");
    d.expect("id:status-selection", "label", "已选择 1 行");
    d.send("key escape");
    d.expect("id:status-selection", "label", "已选择 2 行");
    d.send("click id:icon-sort-1");
    d.expect("id:table-cell-1", "label", "1");
    d.expect("id:status-selection", "label", "已选择 2 行");
    d.menu("id:col-header-1", 1);
    d.expect("id:status-selection", "label", "已选择 2 行");
    d.send("click id:table-cell-1 right");
    d.expect("role:menuitem id:0", "label", "复制所选行");
    d.send("key escape");
    d.expect("id:table-cell-1", "label", "10");
    d.send("key ctrl-f");
    d.expect("id:preview-search", "role", "textinput");
    d.send("key escape");
    d.absent("id:preview-search");
    d.menu("id:table-cell-1", 5);
    d.expect("id:status-selection", "label", "未选择单元格");
    d.menu("id:col-header-1", 2);
    d.expect("id:table-cell-1", "label", "2");
    d.send("click id:icon-sort-3");
    d.send("click id:icon-sort-1 mods=shift");
    d.expect("id:table-cell-1", "label", "3");
    d.menu("id:col-header-1", 4);
    d.send("resize 860 560");
    d.expect("id:table-cell-1", "label", "3");
    d.menu("id:col-header-1", 5);
    d.menu("id:col-header-1", 7);
    let before = d.expect("id:table-cell-1", "label", "3");
    d.send("click id:toggle-density");
    d.send("wait 150");
    let after = d.expect("id:table-cell-1", "label", "3");
    assert_ne!(before["bounds"]["height"], after["bounds"]["height"]);
    d.send("click id:toggle-inspector");
    d.menu("label:row-10", 8);
    d.expect(inspector, "value", "row-10");
    d.menu("label:row-10", 7);
    d.expect("id:preview-search", "value", "row-10");
    d.absent("label:row-1");
    d.send("key enter");
    d.expect(inspector, "value", "row-10");
    d.send("key escape");
    d.send("key home");
    d.expect(inspector, "value", "10");
    d.absent("id:preview-search");
    d.send("click id:tab.schema");
    d.expect("role:grid within=schema-grid", "role", "grid");
    d.absent("id:icon-sort-1");
    d.send("click id:tab.data");
    d.expect("id:icon-sort-1", "role", "button");
    #[cfg(not(target_os = "macos"))]
    {
        d.send("click id:table-cell-1");
        d.send("click role:menuitem id:menu nth=0");
        d.send("click role:menuitem id:5");
        d.absent("id:preview-grid");
        d.send("click role:menuitem id:menu nth=1");
        d.expect("role:menuitem id:0", "disabled", true);
        d.send("key escape");
    }
    d.send("quit");
}
