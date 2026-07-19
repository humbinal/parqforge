use arrow::record_batch::RecordBatch;
use arrow::util::display::{ArrayFormatter, FormatOptions};

use crate::Result;

/// 将一组 RecordBatch 展平为字符串表格行。
///
/// 使用 arrow 官方 `ArrayFormatter`，对齐 pyarrow/pandas 的值显示（时间戳、浮点、
/// 嵌套等）；null 统一显示为 `null`。
pub fn batches_to_rows(batches: &[RecordBatch]) -> Result<Vec<Vec<String>>> {
    let opts = FormatOptions::default().with_null("null");
    let mut rows = Vec::new();
    for batch in batches {
        let formatters = batch
            .columns()
            .iter()
            .map(|c| ArrayFormatter::try_new(c, &opts))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        for r in 0..batch.num_rows() {
            let row = formatters.iter().map(|f| f.value(r).to_string()).collect();
            rows.push(row);
        }
    }
    Ok(rows)
}
