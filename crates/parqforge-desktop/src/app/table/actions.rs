//! Actions use the clicked cell's original row, even after sorting or filtering.
use super::{Grid, GridSelection, StringTable, clipboard::copy_selection, encode::Format, tr};
use crate::app::notice;
use gpui_kit::{
    App, Context, Focusable, WeakEntity, Window,
    component::{
        menu::{PopupMenu, PopupMenuItem},
        table::ColumnSort,
    },
};

type Handle = WeakEntity<Grid>;

fn command(label: &str, f: impl Fn(&mut Window, &mut App) + 'static) -> PopupMenuItem {
    PopupMenuItem::new(tr(label)).on_click(move |_, window, cx| f(window, cx))
}

fn copy(label: &str, text: String) -> PopupMenuItem {
    command(label, move |window, cx| {
        notice::copy(text.clone(), "grid.copied", window, cx);
    })
}

pub(super) fn select_number(
    grid: &mut Grid,
    row: usize,
    e: &gpui_kit::ClickEvent,
    window: &mut Window,
    cx: &mut Context<Grid>,
) {
    window.focus(&grid.focus_handle(cx), cx);
    let mods = e.modifiers();
    let toggle = mods.secondary(cx);
    let data = grid.delegate();
    let anchor = data
        .number_anchor
        .filter(|_| mods.shift && grid.selected_row().is_some())
        .and_then(|id| (0..data.visible_count()).find(|&i| data.original_index(i) == Some(id)))
        .or(grid.selected_row())
        .unwrap_or(row);
    if !mods.shift {
        grid.delegate_mut().number_anchor = grid.delegate().original_index(row);
    }
    let mut rows = if toggle {
        grid.selected_rows(cx)
    } else {
        Vec::new()
    };
    if mods.shift {
        let range = anchor.min(row)..=anchor.max(row);
        rows.retain(|i| !range.contains(i));
        if row < anchor {
            rows.extend(range.rev());
        } else {
            rows.extend(range);
        }
    } else if toggle && grid.is_row_selected(row, cx) {
        rows.retain(|i| *i != row);
    } else {
        rows.push(row);
    }
    grid.set_selected_rows(rows, cx);
}

pub(super) fn selection_menu(
    mut menu: PopupMenu,
    handle: Handle,
    data: &StringTable,
    range: bool,
) -> PopupMenu {
    let (plain, headers, export) = if range {
        ("grid.range", "grid.range_headers", "export.range_action")
    } else {
        ("grid.rows", "grid.headers", "export.rows_action")
    };
    for (label, format) in [
        (plain, Format::Tsv),
        (headers, Format::Headers),
        ("grid.array", Format::Json),
        ("grid.csv", Format::Csv),
    ] {
        let target = handle.clone();
        menu = menu.item(command(label, move |window, cx| {
            if let Some(grid) = target.upgrade() {
                copy_selection(&grid, format, window, cx)
            }
        }));
    }
    menu = menu
        .separator()
        .item(command("grid.deselect", move |_, cx| {
            let _ = handle.update(cx, |grid, cx| grid.clear_selection(cx));
        }));
    if data.cells.batch.is_some() {
        menu = menu.item(PopupMenuItem::new(tr(export)).action(Box::new(crate::app::ExportData)));
    }
    menu
}

impl StringTable {
    pub(in crate::app) fn keyboard_menu(
        menu: PopupMenu,
        handle: &Handle,
        cx: &mut Context<PopupMenu>,
    ) -> PopupMenu {
        let Some(grid) = handle.upgrade() else {
            return menu;
        };
        if let Some((row, col)) = grid.read(cx).selected_cell() {
            cell_menu(menu, handle, row, col, cx)
        } else if grid.read(cx).selected_row_count(cx) > 0 {
            selection_menu(menu, handle.clone(), grid.read(cx).delegate(), false)
        } else {
            menu
        }
    }

    pub(in crate::app) fn pin_limit(&self, table: &Grid, width: f32) -> usize {
        let mut remaining = width - 110. - f32::from(table.col_width(0).unwrap_or_default());
        (1..=self.pinned)
            .take_while(|&col| {
                remaining -= f32::from(table.col_width(col).unwrap_or_default());
                remaining >= 0.
            })
            .count()
    }

    pub(in crate::app) fn needs_pin_update(&self, table: &Grid, width: f32) -> bool {
        self.pin_limit(table, width) != self.effective_pin
    }
    pub(in crate::app) fn sync_pin(table: &mut Grid, width: f32, cx: &mut Context<Grid>) {
        let limit = table.delegate().pin_limit(table, width);
        if limit != table.delegate().effective_pin {
            table.delegate_mut().effective_pin = limit;
            table.refresh(cx);
            cx.notify();
        }
    }
}

pub(super) fn cell_menu(
    menu: PopupMenu,
    table: &Handle,
    row: usize,
    col: usize,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let Some(grid) = table.upgrade() else {
        return menu;
    };
    if let GridSelection::Range { rows, cols } = GridSelection::read(grid.read(cx), cx)
        && rows.contains(&row)
        && cols.contains(&col)
    {
        return selection_menu(menu, table.clone(), grid.read(cx).delegate(), true);
    }
    if grid.read(cx).is_row_selected(row, cx) {
        return selection_menu(menu, table.clone(), grid.read(cx).delegate(), false);
    }
    if col == 0 {
        grid.update(cx, |grid, cx| grid.set_selected_row(row, cx));
        return selection_menu(menu, table.clone(), grid.read(cx).delegate(), false);
    }
    let data = grid.read(cx).delegate();
    let Some(original) = data.original_index(row) else {
        return menu;
    };
    let host = data.host.clone();
    let name = data.columns[col].clone();
    let kind = data.display_type(col).unwrap_or_default().to_owned();
    let cell = data.cells.clone();
    let lookup = data.cells.clone();
    let field_view = data.cells.batch.is_none();
    let copy_row = |json| {
        let table = table.clone();
        command(
            if json { "grid.json" } else { "grid.row" },
            move |window, cx| {
                if let Some(grid) = table.upgrade() {
                    StringTable::copy_row(&grid, original, json, window, cx);
                }
            },
        )
    };
    if grid.read(cx).selected_cell() != Some((row, col)) {
        grid.update(cx, |table, cx| table.set_selected_cell(row, col, cx));
    }
    let menu = menu
        .item(command("grid.cell", move |window, cx| {
            let text = cell.full(original, col).into_owned();
            notice::copy(text, "cell.copied", window, cx);
        }))
        .item(copy_row(false))
        .item(copy_row(true))
        .separator();
    if field_view {
        let all = table.clone();
        return menu.item(command("schema.copy_all", move |window, cx| {
            if let Some(grid) = all.upgrade() {
                StringTable::copy_all(&grid, window, cx);
            }
        }));
    }
    let Some(host) = host else { return menu };
    let inspect = host.clone();
    menu.item(copy("grid.name", name))
        .item(copy("grid.kind", kind))
        .separator()
        .item(command("grid.same", move |window, cx| {
            let _ = host.update(cx, |app, cx| {
                app.find_same(lookup.full(original, col).into_owned(), window, cx)
            });
        }))
        .item(command("grid.inspect", move |window, cx| {
            let _ = inspect.update(cx, |app, cx| {
                app.set_inspector_open(true, window, cx);
            });
        }))
}

pub(super) fn header_menu(
    menu: PopupMenu,
    table: &Handle,
    col: usize,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let Some(grid) = table.upgrade() else {
        return menu;
    };
    let data = grid.read(cx).delegate();
    let sort = |label: &str, direction: Option<ColumnSort>| {
        let handle = table.clone();
        command(label, move |window, cx| {
            let _ = handle.update(cx, |table, cx| {
                let selected = table.selected_rows(cx);
                // Kit seeds its private multi-sort keys from the columns at construction.
                let mut data = std::mem::replace(table.delegate_mut(), StringTable::empty());
                data.sort = direction.map(|dir| (col, dir)).into_iter().collect();
                data.sort_preview(window, cx);
                table.clear_selection(cx);
                *table = data.into_state(window, cx);
                if !selected.is_empty() {
                    table.set_selected_rows(selected, cx);
                }
                // A new TableState has a new focus handle. Restore it after the menu dismisses.
                let focus = table.focus_handle(cx);
                window.defer(cx, move |window, cx| focus.focus(window, cx));
                cx.notify();
            });
        })
    };
    let fit = table.clone();
    let host = data.host.clone();
    let pin_to = |label: &str, count| {
        let host = host.clone();
        let handle = table.clone();
        command(label, move |window, cx| {
            let Some(app) = host.as_ref().and_then(|h| h.upgrade()) else {
                return;
            };
            let width = app.read(cx).pane_layout(window).center;
            let _ = handle.update(cx, |table, cx| {
                table.delegate_mut().pinned = count;
                StringTable::sync_pin(table, width, cx);
                table.scroll_to_col(table.delegate().effective_pin + 1, cx);
                cx.notify();
                if table.delegate().effective_pin < count {
                    notice::warn("grid.pin_limit", window, cx);
                }
            });
        })
    };
    menu.item(sort("grid.asc", Some(ColumnSort::Ascending)))
        .item(sort("grid.desc", Some(ColumnSort::Descending)))
        .item(sort("grid.clear", None).disabled(data.sort.is_empty()))
        .separator()
        .item(pin_to("grid.pin", col).disabled(col + 1 == data.columns.len()))
        .item(pin_to("grid.unpin", 0).disabled(data.pinned == 0))
        .separator()
        .item(command("grid.fit", move |window, cx| {
            let _ = fit.update(cx, |table, cx| {
                table.fit_col(col, window, cx);
            });
        }))
        .item(copy("grid.name", data.columns[col].clone()))
        .item(copy(
            "grid.kind",
            data.display_type(col).unwrap_or_default().to_owned(),
        ))
}
