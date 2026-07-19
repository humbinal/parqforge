//! 生成测试用样例数据：
//!   target/sample/sample.parquet                          （单文件，多列多类型，多 row group）
//!   target/sample/dataset/date=.../region=.../part.parquet（分区数据集）
//!
//! 运行：cargo run -p parqforge-core --example gen_sample

use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use arrow::array::{
    BooleanArray, Date32Array, Float64Array, Int64Array, StringArray, TimestampMillisecondArray,
};
use arrow::datatypes::{DataType, Field, Schema, SchemaRef, TimeUnit};
use arrow::record_batch::RecordBatch;
use parquet::arrow::ArrowWriter;
use parquet::file::properties::WriterProperties;

fn schema() -> SchemaRef {
    Arc::new(Schema::new(vec![
        Field::new("id", DataType::Int64, false),
        Field::new("name", DataType::Utf8, true),
        Field::new("value", DataType::Float64, true),
        Field::new("active", DataType::Boolean, true),
        Field::new("category", DataType::Utf8, false),
        Field::new("event_date", DataType::Date32, true),
        Field::new(
            "created_at",
            DataType::Timestamp(TimeUnit::Millisecond, None),
            true,
        ),
    ]))
}

fn batch(start: i64, n: i64) -> RecordBatch {
    let ids: Vec<i64> = (start..start + n).collect();
    let names: Vec<Option<String>> = ids
        .iter()
        .map(|i| {
            if i % 7 == 0 {
                None
            } else {
                Some(format!("row-{i}"))
            }
        })
        .collect();
    let values: Vec<Option<f64>> = ids.iter().map(|i| Some(*i as f64 * 1.5)).collect();
    let active: Vec<Option<bool>> = ids
        .iter()
        .map(|i| if i % 5 == 0 { None } else { Some(i % 2 == 0) })
        .collect();
    let cats = ["alpha", "beta", "gamma"];
    let category: Vec<&str> = ids.iter().map(|i| cats[(*i as usize) % 3]).collect();
    // Date32 = 距 1970-01-01 的天数；Timestamp(ms) 从某基准递增。
    let event_date: Vec<Option<i32>> = ids
        .iter()
        .map(|i| Some(20_000 + (*i as i32 % 30)))
        .collect();
    let created_at: Vec<Option<i64>> = ids
        .iter()
        .map(|i| Some(1_720_000_000_000 + i * 3_600_000))
        .collect();

    RecordBatch::try_new(
        schema(),
        vec![
            Arc::new(Int64Array::from(ids)),
            Arc::new(StringArray::from(names)),
            Arc::new(Float64Array::from(values)),
            Arc::new(BooleanArray::from(active)),
            Arc::new(StringArray::from(category)),
            Arc::new(Date32Array::from(event_date)),
            Arc::new(TimestampMillisecondArray::from(created_at)),
        ],
    )
    .unwrap()
}

fn write(path: &Path, start: i64, n: i64) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    // 小 row group，便于验证 tail 只解码尾部 row group。
    let props = WriterProperties::builder()
        .set_max_row_group_row_count(Some(25))
        .build();
    let file = File::create(path).unwrap();
    let mut w = ArrowWriter::try_new(file, schema(), Some(props)).unwrap();
    w.write(&batch(start, n)).unwrap();
    w.close().unwrap();
    println!("wrote {} ({} rows)", path.display(), n);
}

/// 宽表：多列 + 长文本，用于验证 CLI 列折行/单元格省略与 GUI 横向滚动。
fn write_wide(path: &Path, n: i64) {
    use arrow::array::ArrayRef;

    const NCOL: usize = 20;
    let mut fields = vec![Field::new("id", DataType::Int64, false)];
    for j in 0..NCOL {
        fields.push(Field::new(format!("c{j:02}"), DataType::Int64, true));
    }
    fields.push(Field::new("description", DataType::Utf8, true));
    fields.push(Field::new("tags", DataType::Utf8, true));
    let schema = Arc::new(Schema::new(fields));

    let ids: Vec<i64> = (0..n).collect();
    let mut cols: Vec<ArrayRef> = vec![Arc::new(Int64Array::from(ids.clone()))];
    for j in 0..NCOL {
        let v: Vec<Option<i64>> = ids.iter().map(|i| Some(i * 100 + j as i64)).collect();
        cols.push(Arc::new(Int64Array::from(v)));
    }
    let desc: Vec<Option<String>> = ids
        .iter()
        .map(|i| {
            Some(format!(
                "第 {i} 行的一段很长的描述文本，用于验证 CLI 单元格省略与 GUI 横向滚动 —— Lorem ipsum dolor sit amet consectetur adipiscing {i}"
            ))
        })
        .collect();
    cols.push(Arc::new(StringArray::from(desc)));
    let tags: Vec<Option<String>> = ids
        .iter()
        .map(|i| Some(format!("[alpha, beta, gamma, delta, epsilon, item-{i}]")))
        .collect();
    cols.push(Arc::new(StringArray::from(tags)));

    let batch = RecordBatch::try_new(schema.clone(), cols).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let props = WriterProperties::builder()
        .set_max_row_group_row_count(Some(25))
        .build();
    let file = File::create(path).unwrap();
    let mut w = ArrowWriter::try_new(file, schema, Some(props)).unwrap();
    w.write(&batch).unwrap();
    w.close().unwrap();
    println!("wrote {} ({} rows, {} cols)", path.display(), n, NCOL + 3);
}

/// 大文件（超过 GUI 的 10 万行上限），用于验证截断提示。
fn write_big(path: &Path, n: i64) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let props = WriterProperties::builder().build(); // 默认较大 row group
    let file = File::create(path).unwrap();
    let mut w = ArrowWriter::try_new(file, schema(), Some(props)).unwrap();
    // 分批写，避免一次性构造超大数组。
    let mut start = 0;
    while start < n {
        let chunk = (n - start).min(50_000);
        w.write(&batch(start, chunk)).unwrap();
        start += chunk;
    }
    w.close().unwrap();
    println!("wrote {} ({} rows)", path.display(), n);
}

fn main() {
    let root = Path::new("target/sample");
    write(&root.join("sample.parquet"), 0, 100);
    write_wide(&root.join("wide.parquet"), 60);
    write_big(&root.join("big.parquet"), 150_000);

    // 分区数据集：date / region 两级分区。
    let ds = root.join("dataset");
    write(&ds.join("date=2026-07-12/region=us/part.parquet"), 0, 30);
    write(&ds.join("date=2026-07-12/region=eu/part.parquet"), 100, 20);
    write(&ds.join("date=2026-07-13/region=us/part.parquet"), 200, 40);

    println!("\nsamples ready under target/sample/");
}
