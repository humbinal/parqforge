//! Immutable cells shared by the grid and background search/sort tasks.
//! Row indices here are always original page indices, column zero is the gutter.
use std::{
    borrow::Cow,
    fmt::{self, Write},
};

use arrow::util::display::{ArrayFormatter, FormatOptions};
use parqforge_core as core;
use unicode_segmentation::UnicodeSegmentation;

// Covers a normal column even for multibyte text. Wide columns can request more.
const PREVIEW_BYTES: usize = 160;

struct Prefix {
    text: String,
    limit: usize,
    clipped: bool,
}

impl Write for Prefix {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let left = self.limit - self.text.len();
        if s.len() <= left {
            self.text.push_str(s);
            return Ok(());
        }
        self.text.push_str(&s[..s.floor_char_boundary(left)]);
        self.clipped = true;
        // Propagate back through the Arrow list formatter; don't visit the tail.
        Err(fmt::Error)
    }
}

fn prefix(value: impl fmt::Display, limit: usize) -> (String, bool) {
    let mut out = Prefix {
        text: String::new(),
        limit,
        clipped: false,
    };
    if write!(out, "{value}").is_err() {
        assert!(
            out.clipped,
            "Arrow formatting failed before reaching the preview limit"
        );
        // The final grapheme may continue beyond the byte boundary.
        if let Some((i, _)) = out.text.grapheme_indices(true).next_back() {
            out.text.truncate(i);
        }
        out.text.push('…');
    }
    (out.text, out.clipped)
}

#[derive(Default)]
pub(super) struct Cells {
    pub(super) rows: Vec<Vec<String>>,
    pub(super) batch: Option<core::Batch>,
    ends: Vec<usize>,
    // One flag per Arrow cell. A literal ellipsis in the data is never a marker.
    clipped: Vec<bool>,
}

impl Cells {
    pub(super) fn plain(rows: Vec<Vec<String>>) -> Self {
        Self {
            rows,
            ..Self::default()
        }
    }

    pub(super) fn from_batch(batch: core::Batch) -> core::Result<Self> {
        let options = FormatOptions::default().with_null("null");
        let mut rows = Vec::with_capacity(batch.num_rows());
        let mut ends = Vec::with_capacity(batch.batches.len());
        let mut clipped = Vec::with_capacity(batch.num_rows() * batch.schema.fields().len());
        for chunk in &batch.batches {
            let formats = chunk
                .columns()
                .iter()
                .map(|a| ArrayFormatter::try_new(a, &options))
                .collect::<Result<Vec<_>, _>>()?;
            for i in 0..chunk.num_rows() {
                let mut row = Vec::with_capacity(formats.len() + 1);
                row.push((rows.len() + 1).to_string());
                for fmt in &formats {
                    let (text, cut) = prefix(fmt.value(i), PREVIEW_BYTES);
                    clipped.push(cut);
                    row.push(text);
                }
                rows.push(row);
            }
            ends.push(rows.len());
        }
        Ok(Self {
            rows,
            batch: Some(batch),
            ends,
            clipped,
        })
    }

    /// Share Arrow buffers for consecutive rows. Only gather a chunk when
    /// the view is sorted, filtered or crosses a batch boundary.
    pub(super) fn project<'a>(
        &'a self,
        rows: impl Iterator<Item = usize> + 'a,
        columns: &[usize],
    ) -> anyhow::Result<impl Iterator<Item = anyhow::Result<arrow::record_batch::RecordBatch>> + 'a>
    {
        let data = self
            .batch
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("missing preview"))?;
        let projected = data
            .batches
            .iter()
            .map(|batch| batch.project(columns))
            .collect::<Result<Vec<_>, _>>()?;
        let mut locations = rows.map(|id| self.location(id));
        let mut chunk = Vec::with_capacity(1024);
        Ok(std::iter::from_fn(move || {
            chunk.clear();
            chunk.extend(locations.by_ref().take(1024));
            let &(batch, start) = chunk.first()?;
            Some(
                if chunk
                    .iter()
                    .enumerate()
                    .all(|(i, &pos)| pos == (batch, start + i))
                {
                    Ok(projected[batch].slice(start, chunk.len()))
                } else {
                    let batches: Vec<_> = projected.iter().collect();
                    arrow::compute::interleave_record_batch(&batches, &chunk).map_err(Into::into)
                },
            )
        }))
    }

    pub(super) fn location(&self, row: usize) -> (usize, usize) {
        let i = self.ends.partition_point(|&end| end <= row);
        let start = if i == 0 { 0 } else { self.ends[i - 1] };
        (i, row - start)
    }

    pub(super) fn clipped(&self, row: usize, col: usize) -> bool {
        col > 0
            && !self.clipped.is_empty()
            && self.clipped[row * (self.rows[row].len() - 1) + col - 1]
    }

    fn format(&self, row: usize, col: usize, limit: Option<usize>) -> (String, bool) {
        let (i, offset) = self.location(row);
        let batch = self
            .batch
            .as_ref()
            .expect("only Arrow cells can be clipped");
        let array = batch.batches[i].column(col - 1);
        let options = FormatOptions::default().with_null("null");
        let fmt = ArrayFormatter::try_new(array, &options).expect("formatter validated at load");
        match limit {
            Some(n) => prefix(fmt.value(offset), n),
            None => (fmt.value(offset).to_string(), false),
        }
    }

    pub(super) fn full(&self, row: usize, col: usize) -> Cow<'_, str> {
        if self.clipped(row, col) {
            Cow::Owned(self.format(row, col, None).0)
        } else {
            Cow::Borrowed(&self.rows[row][col])
        }
    }

    pub(super) fn display(&self, row: usize, col: usize, budget: usize) -> (Cow<'_, str>, bool) {
        let clipped = self.clipped(row, col);
        if budget > PREVIEW_BYTES && clipped {
            let (value, truncated) = self.format(row, col, Some(budget));
            (Cow::Owned(value), truncated)
        } else {
            (Cow::Borrowed(&self.rows[row][col]), clipped)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arrow::{
        array::{ArrayRef, Float64Builder, ListBuilder},
        record_batch::RecordBatch,
    };
    use std::sync::Arc;

    #[test]
    fn preview_stops_on_grapheme_boundaries_and_preserves_literal_ellipsis() {
        assert_eq!(prefix("短…", 6), ("短…".into(), false));
        assert_eq!(prefix("a猫🐱", 3), ("…".into(), true));
        assert_eq!(prefix("a👩‍💻b", 8), ("a…".into(), true));
        assert_eq!(prefix("ae\u{301}bc", 3), ("a…".into(), true));
    }

    #[test]
    fn nested_preview_matches_arrow_without_losing_tail_or_nulls() {
        let mut list = ListBuilder::new(ListBuilder::new(Float64Builder::new()));
        list.append(false);
        list.append(true);
        for i in 0..16 {
            for j in 0..16 {
                list.values().values().append_value((i * 16 + j) as f64);
            }
            list.values().append(true);
        }
        list.append(true);
        let batch =
            RecordBatch::try_from_iter([("grid", Arc::new(list.finish()) as ArrayRef)]).unwrap();
        let original = core::batches_to_rows(std::slice::from_ref(&batch)).unwrap();
        let cells = Cells::from_batch(core::Batch {
            schema: batch.schema(),
            batches: vec![batch],
        })
        .unwrap();
        for (row, values) in original.iter().enumerate() {
            assert_eq!(cells.full(row, 1), values[0]);
        }
        assert!(cells.clipped(2, 1));
        assert!(cells.rows[2][1].len() <= PREVIEW_BYTES + '…'.len_utf8());
        let (wider, clipped) = cells.display(2, 1, 400);
        assert!(clipped);
        assert!(wider.len() > cells.rows[2][1].len());
        assert!(original[2][0].starts_with(wider.strip_suffix('…').unwrap()));
    }
}
