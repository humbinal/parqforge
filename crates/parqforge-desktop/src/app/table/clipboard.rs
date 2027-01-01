//! Copy in display order, projecting only the requested columns (the gutter is column 0).
use super::encode::{Format, TooLarge};
use super::{Grid, GridSelection, StringTable};
use crate::app::notice;
use gpui_kit::{App, Entity, Window};
use std::ops::Range;

fn publish(result: anyhow::Result<String>, window: &mut Window, cx: &mut App) {
    match result {
        Ok(text) => notice::copy(text, "grid.copied", window, cx),
        Err(error) if error.is::<TooLarge>() => notice::error("grid.too_large", window, cx),
        Err(_) => notice::error("grid.copy_error", window, cx),
    }
}

pub(super) fn copy_selection(
    grid: &Entity<Grid>,
    format: Format,
    window: &mut Window,
    cx: &mut App,
) {
    let grid = grid.read(cx);
    let data = grid.delegate();
    let result = match GridSelection::read(grid, cx) {
        GridSelection::None => return,
        GridSelection::Cell(row, col) if matches!(format, Format::Tsv) => {
            if let Some(value) = data.full_value(row, col) {
                notice::copy(value.into_owned(), "cell.copied", window, cx);
            }
            return;
        }
        // With one active cell, copy-with-headers retains its whole-row meaning.
        GridSelection::Cell(row, _) => {
            data.encode_visible(row..row + 1, 1..data.column_count(), format)
        }
        GridSelection::Range { rows, cols } => data.encode_visible(rows, cols, format),
        GridSelection::Rows(_) => data.encode_visible(
            grid.selected_rows(cx).into_iter(),
            1..data.column_count(),
            format,
        ),
    };
    publish(result, window, cx);
}

impl StringTable {
    pub(in crate::app) fn copy_selected(grid: &Entity<Grid>, window: &mut Window, cx: &mut App) {
        copy_selection(grid, Format::Tsv, window, cx)
    }

    pub(in crate::app) fn copy_headers(grid: &Entity<Grid>, window: &mut Window, cx: &mut App) {
        copy_selection(grid, Format::Headers, window, cx)
    }

    pub(in crate::app) fn copy_all(grid: &Entity<Grid>, window: &mut Window, cx: &mut App) {
        let data = grid.read(cx).delegate();
        publish(
            data.encode_visible(
                0..data.visible_count(),
                1..data.column_count(),
                Format::Headers,
            ),
            window,
            cx,
        );
    }

    // Kit copies small rectangular selections directly. Its default handler
    // skips all-empty selections and has no byte limit for expanded values.
    pub(in crate::app) fn native_copy(grid: &Grid, cx: &App) -> bool {
        let GridSelection::Range { rows, cols } = GridSelection::read(grid, cx) else {
            return false;
        };
        if rows.len().saturating_mul(cols.len()) > 4096 {
            return false;
        }
        let data = grid.delegate();
        let mut nonempty = false;
        for row in rows {
            let Some(id) = data.original_index(row) else {
                return false;
            };
            for col in cols.clone() {
                let text = &data.cells.rows[id][col];
                if data.cells.clipped(id, col) || text.len() > 1024 {
                    return false;
                }
                nonempty |= !text.is_empty();
            }
        }
        nonempty
    }

    pub(super) fn encode_visible(
        &self,
        rows: impl Iterator<Item = usize>,
        cols: Range<usize>,
        format: Format,
    ) -> anyhow::Result<String> {
        self.encode_rows(rows.filter_map(|i| self.original_index(i)), cols, format)
    }

    pub(super) fn copy_row(
        grid: &Entity<Grid>,
        original: usize,
        json: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let data = grid.read(cx).delegate();
        let result = if json {
            data.row_json(original)
        } else {
            data.encode_rows(
                std::iter::once(original),
                1..data.column_count(),
                Format::Tsv,
            )
        };
        publish(result, window, cx);
    }
}
