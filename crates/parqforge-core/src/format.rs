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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use arrow::array::{ArrayRef, TimestampMicrosecondArray};

    use super::*;

    #[test]
    fn formats_timestamps_with_iana_and_fixed_offset_timezones() {
        // Midnight UTC on January 1 and July 1, 1970.
        let instants =
            TimestampMicrosecondArray::from(vec![Some(0), Some(15_638_400_000_000), None]);
        let zones = [
            ("utc", "UTC"),
            ("new_york", "America/New_York"),
            ("shanghai", "Asia/Shanghai"),
            ("plus_06", "+06:00"),
            ("minus_0530", "-05:30"),
        ];
        let columns = zones.map(|(name, zone)| {
            let array: ArrayRef = Arc::new(instants.clone().with_timezone(zone));
            (name, array)
        });
        let batch = RecordBatch::try_from_iter(columns).unwrap();
        let rows = batches_to_rows(&[batch]).unwrap();
        assert_eq!(
            rows[0],
            [
                "1970-01-01T00:00:00Z",
                "1969-12-31T19:00:00-05:00",
                "1970-01-01T08:00:00+08:00",
                "1970-01-01T06:00:00+06:00",
                "1969-12-31T18:30:00-05:30",
            ]
        );
        assert_eq!(
            rows[1],
            [
                "1970-07-01T00:00:00Z",
                "1970-06-30T20:00:00-04:00",
                "1970-07-01T08:00:00+08:00",
                "1970-07-01T06:00:00+06:00",
                "1970-06-30T18:30:00-05:30",
            ]
        );
        assert_eq!(rows[2], ["null"; 5]);
    }
}
