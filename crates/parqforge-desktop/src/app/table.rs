//! Virtualized preview table shared by data and schema views.
use std::sync::Arc;

use gpui_kit::{
    Context, Pixels, WeakEntity, Window,
    component::table::{ColumnSort, TableState},
};
use parqforge_core as core;

mod actions;
mod clipboard;
mod encode;
mod render;
mod selection;
pub(super) use selection::GridSelection;
mod sort;

use super::{ParqForgeApp, appearance::UiDensity, preview::Cells, search::Matches, tr};

pub(super) type Grid = TableState<StringTable>;

const WIDTH_SAMPLE_ROWS: usize = 4_096;
const MAX_SAMPLE_CHARACTERS: usize = 96;

pub(super) struct StringTable {
    columns: Vec<String>,
    display_types: Vec<String>,
    pub(super) cells: Arc<Cells>,
    sample_widths: Vec<usize>,
    order: Option<Vec<usize>>,
    filtered: Option<Vec<usize>>,
    matches: Option<Matches>,
    current_hit: Option<(usize, usize)>,
    pub(super) host: Option<WeakEntity<ParqForgeApp>>,
    pub(super) widths: Vec<Pixels>,
    pinned: usize,
    effective_pin: usize,
    density: UiDensity,
    sort: Vec<(usize, ColumnSort)>,
    sort_generation: u64,
    number_anchor: Option<usize>,
}

impl StringTable {
    fn build(columns: Vec<String>, mut rows: Vec<Vec<String>>) -> Self {
        for (i, row) in rows.iter_mut().enumerate() {
            row.insert(0, (i + 1).to_string());
        }
        Self::with_cells(columns, Cells::plain(rows))
    }

    fn with_cells(mut columns: Vec<String>, cells: Cells) -> Self {
        if !columns.is_empty() {
            columns.insert(0, "#".to_owned());
        }
        let sample_widths = compute_widths(columns.len(), &cells.rows);
        Self {
            columns,
            display_types: Vec::new(),
            cells: Arc::new(cells),
            sample_widths,
            order: None,
            filtered: None,
            matches: None,
            current_hit: None,
            host: None,
            widths: Vec::new(),
            pinned: 0,
            effective_pin: 0,
            density: UiDensity::Compact,
            sort: Vec::new(),
            sort_generation: 0,
            number_anchor: None,
        }
    }

    pub(super) fn from_batch(
        batch: core::Batch,
        fields: &[core::ColumnInfo],
    ) -> core::Result<Self> {
        let mut table = Self::with_cells(batch.column_names(), Cells::from_batch(batch)?);
        table.display_types = fields
            .iter()
            .map(|field| field.display_type.clone())
            .collect();
        Ok(table)
    }

    pub(super) fn empty() -> Self {
        Self::build(Vec::new(), Vec::new())
    }

    pub(super) fn row_count(&self) -> usize {
        self.cells.rows.len()
    }

    pub(super) fn column_name(&self, col: usize) -> &str {
        &self.columns[col]
    }

    pub(super) fn column_count(&self) -> usize {
        self.columns.len()
    }

    fn ordered_rows(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.cells.rows.len())
            .map(|index| self.order.as_ref().map_or(index, |order| order[index]))
    }

    pub(super) fn filtered(&self) -> bool {
        self.filtered.is_some()
    }

    pub(super) fn sorted(&self) -> bool {
        !self.sort.is_empty()
    }

    pub(super) fn original_index(&self, row: usize) -> Option<usize> {
        if let Some(filtered) = &self.filtered {
            filtered.get(row).copied()
        } else if let Some(order) = &self.order {
            order.get(row).copied()
        } else {
            (row < self.cells.rows.len()).then_some(row)
        }
    }

    pub(super) fn visible_count(&self) -> usize {
        self.filtered
            .as_ref()
            .map_or(self.cells.rows.len(), Vec::len)
    }

    fn value(&self, row: usize, col: usize) -> Option<&str> {
        let original = self.original_index(row)?;
        let index = if self.is_row_number(col) {
            row
        } else {
            original
        };
        self.cells.rows.get(index)?.get(col).map(String::as_str)
    }

    pub(super) fn full_value(&self, row: usize, col: usize) -> Option<std::borrow::Cow<'_, str>> {
        let original = self.original_index(row)?;
        if col == 0 {
            return self.value(row, col).map(Into::into);
        }
        self.columns.get(col)?;
        Some(self.cells.full(original, col))
    }

    pub(super) fn track_hit(&mut self, selected: Option<(usize, usize)>) {
        self.current_hit = selected.filter(|&(row, col)| {
            self.matches
                .as_ref()
                .and_then(|hits| {
                    let original = self.original_index(row)?;
                    hits.highlights(original, col, || self.cells.full(original, col))
                })
                .is_some()
        });
    }

    pub(super) fn match_column(&self, row: usize) -> Option<usize> {
        self.matches
            .as_ref()?
            .first
            .get(self.original_index(row)?)
            .copied()
            .flatten()
    }
    #[cfg(test)]
    fn set_query(&mut self, query: String) {
        self.matches = (!query.is_empty())
            .then(|| Matches::scan(&self.cells, 1, &query, Default::default(), || false).unwrap());
        self.filter_rows();
    }

    pub(super) fn set_density(&mut self, density: UiDensity) {
        self.density = density;
        self.widths.clear();
    }

    fn filter_rows(&mut self) {
        self.filtered = self.matches.as_ref().map(|hits| {
            self.ordered_rows()
                .filter(|&index| hits.first[index].is_some())
                .collect()
        });
    }

    pub(super) fn into_state(
        self,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> TableState<Self> {
        let host = self.host.clone();
        let state = TableState::new(self, window, cx)
            .multiple(true)
            // The sort icon click also bubbles to the column header.
            .col_selectable(false)
            .cell_selectable(true)
            .loop_selection(false)
            .row_header(false)
            .col_movable(false)
            .multi_sort(true);
        if let Some(host) = host {
            cx.subscribe(
                state.selection_events(),
                move |_, _, _: &gpui_kit::base::SelectionChange, cx| {
                    let _ = host.update(cx, |_, cx| cx.notify());
                },
            )
            .detach();
        }
        state
    }

    fn is_null(&self, row: usize, column: usize) -> Option<bool> {
        let index = self.original_index(row)?;
        let (batch, offset) = self.cells.location(index);
        let data = self.cells.batch.as_ref()?.batches.get(batch)?;
        Some(data.column(column.checked_sub(1)?).is_null(offset))
    }

    fn column_type(&self, column: usize) -> Option<&arrow::datatypes::DataType> {
        Some(
            self.cells
                .batch
                .as_ref()?
                .schema
                .field(column.checked_sub(1)?)
                .data_type(),
        )
    }

    fn display_type(&self, column: usize) -> Option<&str> {
        self.display_types
            .get(column.checked_sub(1)?)
            .map(String::as_str)
    }

    fn is_row_number(&self, column: usize) -> bool {
        column == 0
    }

    fn typography(&self) -> (f32, f32, f32) {
        match self.density {
            UiDensity::Compact => (12., 10., 8.),
            UiDensity::Comfortable => (15., 12., 12.),
        }
    }
}

pub(super) trait PreviewState: Sized {
    fn apply_matches(&mut self, hits: Option<Matches>, cx: &mut Context<Self>);
    fn rows_reordered(&mut self, cx: &mut Context<Self>);
}

impl PreviewState for Grid {
    fn apply_matches(&mut self, hits: Option<Matches>, cx: &mut Context<Self>) {
        // Clearing the filter should take the user back to the matched record,
        // including when the table has a nontrivial sort order.
        if hits.is_none() {
            if self.delegate().matches.is_none() {
                return;
            }
            let selected = self
                .selected_cell()
                .and_then(|(row, col)| Some((self.delegate().original_index(row)?, col)));
            let data = self.delegate_mut();
            data.matches = None;
            data.filtered = None;
            data.current_hit = None;
            let restored = selected.and_then(|(id, col)| {
                data.ordered_rows()
                    .position(|i| i == id)
                    .map(|row| (row, col))
            });
            self.refresh(cx);
            if let Some((row, col)) = restored {
                self.set_selected_cell(row, col, cx);
                self.scroll_to_row(row, cx);
                self.scroll_to_col(col, cx);
            }
            cx.notify();
            return;
        }
        self.delegate_mut().matches = hits;
        self.delegate_mut().filter_rows();
        self.rows_reordered(cx);
    }
    fn rows_reordered(&mut self, cx: &mut Context<Self>) {
        // Kit tracks row keys across reordering. Cell coordinates alone become stale.
        self.refresh(cx);
        if self.selected_cell().is_some() {
            self.delegate_mut().current_hit = None;
            self.clear_selection(cx);
        }
        if self.delegate().visible_count() > 0 {
            self.scroll_to_row(0, cx);
        }
        cx.notify();
    }
}

/// Estimate data widths from a bounded prefix of sampled values.
fn compute_widths(columns: usize, rows: &[Vec<String>]) -> Vec<usize> {
    use unicode_width::UnicodeWidthChar;
    let stride = rows.len().div_ceil(WIDTH_SAMPLE_ROWS).max(1);
    (0..columns)
        .map(|col| {
            rows.iter()
                .step_by(stride)
                .chain(rows.last())
                .filter_map(|row| row.get(col))
                .map(|cell| {
                    cell.chars()
                        .take(MAX_SAMPLE_CHARACTERS)
                        .filter_map(UnicodeWidthChar::width)
                        .sum::<usize>()
                })
                .max()
                .unwrap_or_default()
        })
        .collect()
}

pub(super) fn schema_table(info: &core::SchemaInfo) -> StringTable {
    let columns = [
        "schema.name",
        "schema.type",
        "schema.nullable",
        "schema.kind",
        "schema.encodings",
    ]
    .into_iter()
    .map(tr)
    .collect();
    let rows = info
        .columns
        .iter()
        .map(|column| {
            vec![
                column.name.clone(),
                column.display_type.clone(),
                crate::i18n::nullable_label(column.nullable),
                tr(if column.is_partition {
                    "schema.partition"
                } else {
                    "schema.data"
                }),
                column.encodings.clone().unwrap_or_else(|| "-".to_owned()),
            ]
        })
        .collect();
    StringTable::build(columns, rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use arrow::{
        array::{ArrayRef, Int64Array},
        record_batch::RecordBatch,
    };

    #[test]
    fn filtering_keeps_original_row_ids_after_sorting() {
        let mut table = StringTable::build(
            vec!["name".into()],
            vec![
                vec!["Alpha".into()],
                vec!["Beta".into()],
                vec!["alpha-2".into()],
            ],
        );
        table.order = Some(vec![2, 1, 0]);
        table.set_query("alpha".into());
        assert_eq!(table.visible_count(), 2);
        assert_eq!(table.original_index(0), Some(2));
        assert_eq!(table.value(0, 1), Some("alpha-2"));
        assert_eq!(table.original_index(1), Some(0));
        assert_eq!(table.value(1, 1), Some("Alpha"));
        table.set_query(String::new());
        assert_eq!(table.visible_count(), 3);
    }

    #[test]
    fn row_numbers_follow_display_order_after_sorting_and_filtering() {
        let values: ArrayRef = Arc::new(Int64Array::from(vec![7, 20, 60]));
        let batch = RecordBatch::try_from_iter([("value", values)]).unwrap();
        let mut table = StringTable::from_batch(
            core::Batch {
                schema: batch.schema(),
                batches: vec![batch],
            },
            &[],
        )
        .unwrap();
        table.order = Some(vec![2, 1, 0]);
        assert_eq!(table.value(0, 0), Some("1"));
        assert_eq!(table.value(0, 1), Some("60"));

        table.set_query("2".into());
        assert_eq!(table.visible_count(), 1);
        assert_eq!(table.value(0, 0), Some("1"));
        assert_eq!(table.value(0, 1), Some("20"));
        assert_eq!(table.match_column(0), Some(1));
        table.set_query("3".into());
        assert_eq!(table.visible_count(), 0);
    }
}
