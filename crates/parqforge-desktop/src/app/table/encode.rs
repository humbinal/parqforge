//! Serialize original row IDs in display order. Column ranges exclude the gutter.
use super::StringTable;
use std::{
    io::{self, Write},
    ops::Range,
};

#[derive(Clone, Copy)]
pub(super) enum Format {
    Tsv,
    Headers,
    Json,
    Csv,
}

// A copy must either complete or leave the clipboard untouched. Bound the encoded
// bytes, not the row count: one nested list may dwarf an entire page of IDs.
const COPY_BYTES: usize = 64 * 1024 * 1024;

#[derive(Default)]
struct Output {
    bytes: Vec<u8>,
    exceeded: bool,
}

impl Write for Output {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.len() > COPY_BYTES - self.bytes.len() {
            self.exceeded = true;
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Debug)]
pub(super) struct TooLarge;

impl std::fmt::Display for TooLarge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("clipboard output too large")
    }
}

impl StringTable {
    pub(super) fn encode_rows(
        &self,
        rows: impl Iterator<Item = usize>,
        cols: Range<usize>,
        format: Format,
    ) -> anyhow::Result<String> {
        let mut out = Output::default();
        let written = match format {
            Format::Json => self.write_json(rows, cols, &mut out),
            _ => self.write_delimited(rows, cols, format, &mut out),
        };
        if out.exceeded {
            return Err(anyhow::Error::msg(TooLarge));
        }
        written?;
        Ok(String::from_utf8(out.bytes)?)
    }

    fn write_delimited(
        &self,
        rows: impl Iterator<Item = usize>,
        cols: Range<usize>,
        format: Format,
        out: &mut Output,
    ) -> anyhow::Result<()> {
        let mut writer = csv::WriterBuilder::new()
            .delimiter(if matches!(format, Format::Csv) {
                b','
            } else {
                b'\t'
            })
            .from_writer(&mut *out);
        if !matches!(format, Format::Tsv) {
            writer.write_record(&self.columns[cols.clone()])?;
        }
        for id in rows {
            for col in cols.clone() {
                let (value, clipped) = self.cells.display(id, col, COPY_BYTES);
                if clipped {
                    return Err(anyhow::Error::msg(TooLarge));
                }
                writer.write_field(value.as_bytes())?;
            }
            writer.write_record(std::iter::empty::<&[u8]>())?;
        }
        writer.flush()?;
        drop(writer);
        out.bytes.pop();
        Ok(())
    }

    fn field_object(&self, row: usize, cols: Range<usize>) -> serde_json::Value {
        self.columns[cols.clone()]
            .iter()
            .cloned()
            .zip(
                self.cells.rows[row][cols]
                    .iter()
                    .cloned()
                    .map(serde_json::Value::String),
            )
            .collect()
    }

    fn write_json(
        &self,
        rows: impl Iterator<Item = usize>,
        cols: Range<usize>,
        out: &mut Output,
    ) -> anyhow::Result<()> {
        use arrow::json::writer::{JsonArray, WriterBuilder};
        if self.cells.batch.is_none() {
            out.write_all(b"[")?;
            for (i, row) in rows.enumerate() {
                if i > 0 {
                    out.write_all(b",")?;
                }
                serde_json::to_writer(&mut *out, &self.field_object(row, cols.clone()))?;
            }
            out.write_all(b"]")?;
            return Ok(());
        };
        let indices: Vec<_> = cols.map(|c| c - 1).collect();
        let mut writer = WriterBuilder::new()
            .with_explicit_nulls(true)
            .build::<_, JsonArray>(out);
        for batch in self.cells.project(rows, &indices)? {
            writer.write(&batch?)?;
        }
        writer.finish()?;
        Ok(())
    }

    pub(super) fn row_json(&self, original: usize) -> anyhow::Result<String> {
        if self.cells.batch.is_none() {
            return Ok(self
                .field_object(original, 1..self.column_count())
                .to_string());
        }
        use arrow::json::writer::{LineDelimited, WriterBuilder};
        let (i, offset) = self.cells.location(original);
        let batch = self
            .cells
            .batch
            .as_ref()
            .and_then(|data| data.batches.get(i))
            .ok_or_else(|| anyhow::anyhow!("row outside preview"))?;
        let mut out = Output::default();
        let mut writer = WriterBuilder::new()
            .with_explicit_nulls(true)
            .build::<_, LineDelimited>(&mut out);
        let result = writer
            .write(&batch.slice(offset, 1))
            .and_then(|_| writer.finish());
        if out.exceeded {
            return Err(anyhow::Error::msg(TooLarge));
        }
        result?;
        out.bytes.pop();
        Ok(String::from_utf8(out.bytes)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arrow::array::ArrayRef;
    use arrow::{
        array::{BooleanArray, Int64Array, ListArray},
        datatypes::Int64Type,
        record_batch::RecordBatch,
    };
    use parqforge_core as core;
    use std::sync::Arc;

    #[test]
    fn long_values_survive_sort_filter_and_copy_across_batches() {
        use arrow::array::StringArray;
        let prefix = "上海👩‍💻".repeat(20);
        let a = format!("{prefix}alpha…");
        let b = format!("{prefix}tail\t\"\n");
        let batch = RecordBatch::try_from_iter([(
            "name",
            Arc::new(StringArray::from(vec![a.as_str(), b.as_str()])) as ArrayRef,
        )])
        .unwrap();
        let mut table = StringTable::from_batch(
            core::Batch {
                schema: batch.schema(),
                batches: vec![batch.slice(0, 1), batch.slice(1, 1)],
            },
            &[],
        )
        .unwrap();
        assert_eq!(table.value(0, 1), table.value(1, 1));
        assert!(table.cells.clipped(1, 1));
        let (expanded, clipped) = table.cells.display(0, 1, 512);
        assert!(!clipped);
        assert_eq!(expanded, a);
        assert_eq!(table.cells.display(1, 1, 1024).0, b);
        table.order = Some(vec![1, 0]);
        assert_eq!(table.full_value(0, 1).unwrap(), b);
        table.set_query("tail".into());
        assert_eq!(table.visible_count(), 1);
        assert_eq!(table.match_column(0), Some(1));
        table.track_hit(Some((0, 1)));
        assert_eq!(table.current_hit, Some((0, 1)));
        let id = table.original_index(0).unwrap();
        assert_eq!(id, 1);
        for (fmt, delimiter) in [(Format::Tsv, b'\t'), (Format::Csv, b',')] {
            let text = table.encode_rows(std::iter::once(id), 1..2, fmt).unwrap();
            let mut reader = csv::ReaderBuilder::new()
                .delimiter(delimiter)
                .has_headers(matches!(fmt, Format::Csv))
                .from_reader(text.as_bytes());
            assert_eq!(&reader.records().next().unwrap().unwrap()[0], b);
        }
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&table.row_json(id).unwrap()).unwrap()["name"],
            b
        );
    }

    #[test]
    fn json_uses_original_row_and_preserves_types_across_batches() {
        let batch = RecordBatch::try_from_iter([
            ("id", Arc::new(Int64Array::from(vec![10, 20])) as ArrayRef),
            (
                "flag",
                Arc::new(BooleanArray::from(vec![Some(false), None])) as ArrayRef,
            ),
            (
                "items",
                Arc::new(ListArray::from_iter_primitive::<Int64Type, _, _>([
                    Some(vec![Some(1)]),
                    Some(vec![Some(5), None]),
                ])) as ArrayRef,
            ),
        ])
        .unwrap();
        let mut data = StringTable::from_batch(
            core::Batch {
                schema: batch.schema(),
                batches: vec![batch.slice(0, 1), batch.slice(1, 1)],
            },
            &[],
        )
        .unwrap();
        data.order = Some(vec![1, 0]);
        let array = data
            .encode_rows(data.ordered_rows(), 1..4, Format::Json)
            .unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&array).unwrap(),
            serde_json::json!([{"id":20,"flag":null,"items":[5,null]},{"id":10,"flag":false,"items":[1]}])
        );
        data.set_query("20".into());
        let json = data.row_json(data.original_index(0).unwrap()).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&json).unwrap(),
            serde_json::json!({"id":20,"flag":null,"items":[5,null]})
        );
    }

    #[test]
    fn projected_range_preserves_types_order_and_nulls() {
        let batch = RecordBatch::try_from_iter([
            (
                "skip",
                Arc::new(Int64Array::from(vec![8, 9, 10])) as ArrayRef,
            ),
            (
                "flag",
                Arc::new(BooleanArray::from(vec![Some(true), Some(false), None])) as ArrayRef,
            ),
            (
                "value",
                Arc::new(Int64Array::from(vec![10, 21, 30])) as ArrayRef,
            ),
        ])
        .unwrap();
        let mut table = StringTable::from_batch(
            core::Batch {
                schema: batch.schema(),
                batches: vec![batch.slice(0, 1), batch.slice(1, 2)],
            },
            &[],
        )
        .unwrap();
        table.order = Some(vec![2, 1, 0]);
        table.set_query("0".into());
        assert_eq!(table.visible_count(), 2);
        let encode = |format| table.encode_visible(0..2, 2..4, format).unwrap();
        assert_eq!(encode(Format::Headers), "flag\tvalue\nnull\t30\ntrue\t10");
        assert_eq!(encode(Format::Csv), "flag,value\nnull,30\ntrue,10");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&encode(Format::Json)).unwrap(),
            serde_json::json!([{"flag":null,"value":30},{"flag":true,"value":10}])
        );
        assert_eq!(
            table.encode_visible(0..2, 3..4, Format::Tsv).unwrap(),
            "30\n10"
        );
    }

    #[test]
    #[ignore = "manual full-page clipboard encoding timing"]
    fn full_page_copy() {
        use crate::app::document::PAGE_ROWS;
        let batch = RecordBatch::try_from_iter([
            (
                "id",
                Arc::new(Int64Array::from_iter_values(0..PAGE_ROWS as i64)) as ArrayRef,
            ),
            (
                "flag",
                Arc::new(BooleanArray::from(vec![true; PAGE_ROWS])) as ArrayRef,
            ),
            (
                "value",
                Arc::new(Int64Array::from(vec![12; PAGE_ROWS])) as ArrayRef,
            ),
        ])
        .unwrap();
        let table = StringTable::from_batch(
            core::Batch {
                schema: batch.schema(),
                batches: vec![batch],
            },
            &[],
        )
        .unwrap();
        for (name, format) in [
            ("TSV", Format::Tsv),
            ("CSV", Format::Csv),
            ("JSON", Format::Json),
        ] {
            let start = std::time::Instant::now();
            let text = table.encode_visible(0..PAGE_ROWS, 1..4, format).unwrap();
            eprintln!("{name}: {} bytes in {:?}", text.len(), start.elapsed());
            assert_eq!(text.matches("true").count(), PAGE_ROWS);
        }
    }

    #[test]
    fn large_copy_never_returns_a_truncated_result() {
        let data = StringTable::build(vec!["text".into()], vec![vec!["x".repeat(65536)]]);
        let result = data.encode_rows(std::iter::repeat_n(0, 1024), 1..2, Format::Tsv);
        assert!(result.unwrap_err().is::<TooLarge>());
    }

    #[test]
    fn field_copy_preserves_names_headers_and_visible_order() {
        let fields = StringTable::build(
            vec!["字段".into(), "类型".into()],
            vec![
                vec!["标识".into(), "int64".into()],
                vec!["标题".into(), "string".into()],
            ],
        );
        assert_eq!(
            fields.encode_rows(0..1, 1..3, Format::Tsv).unwrap(),
            "标识\tint64"
        );
        assert_eq!(
            fields.encode_rows(0..2, 1..3, Format::Headers).unwrap(),
            "字段\t类型\n标识\tint64\n标题\tstring"
        );
        let json = fields
            .encode_rows([1, 0].into_iter(), 1..3, Format::Json)
            .unwrap();
        let array: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(
            array[0],
            serde_json::json!({"字段":"标题", "类型":"string"})
        );
        assert_eq!(
            array[1],
            serde_json::from_str::<serde_json::Value>(&fields.row_json(0).unwrap()).unwrap()
        );
    }

    #[test]
    fn delimited_copy_quotes_values_and_excludes_row_numbers() {
        let data = StringTable::build(
            vec!["text".into()],
            vec![vec!["a,b".into()], vec!["x\ty\n\"".into()]],
        );
        for (format, delimiter) in [(Format::Csv, b','), (Format::Headers, b'\t')] {
            let text = data.encode_rows([1, 0].into_iter(), 1..2, format).unwrap();
            let mut csv = csv::ReaderBuilder::new()
                .delimiter(delimiter)
                .from_reader(text.as_bytes());
            assert_eq!(
                csv.headers().unwrap().iter().collect::<Vec<_>>(),
                vec!["text"]
            );
            assert_eq!(
                csv.records()
                    .map(|r| r.unwrap()[0].to_owned())
                    .collect::<Vec<_>>(),
                vec!["x\ty\n\"", "a,b"]
            );
        }
    }
}
