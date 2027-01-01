//! Interpret Kit's live selection. Ranges use visible rows and grid columns (zero is the gutter).
use super::Grid;
use gpui_kit::App;
use std::ops::Range;

#[derive(Debug, PartialEq, Eq)]
pub(in crate::app) enum GridSelection {
    None,
    Cell(usize, usize),
    Range {
        rows: Range<usize>,
        cols: Range<usize>,
    },
    Rows(usize),
}

impl GridSelection {
    pub(in crate::app) fn read(grid: &Grid, cx: &App) -> Self {
        if let Some((rows, cols)) = grid.selected_cells() {
            let rows = rows.start..rows.end.min(grid.delegate().visible_count());
            let cols = cols.start.max(1)..cols.end.min(grid.delegate().column_count());
            if rows.is_empty() || cols.is_empty() {
                return Self::None;
            }
            if rows.len() == 1 && cols.len() == 1 {
                return Self::Cell(rows.start, cols.start);
            }
            return Self::Range { rows, cols };
        }
        match grid.selected_row_count(cx) {
            0 => Self::None,
            n => Self::Rows(n),
        }
    }
}
