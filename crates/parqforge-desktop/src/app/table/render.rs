//! GPUI Kit adapter: column sizing, headers and virtualized cell rendering.
use super::{GridSelection, StringTable, WIDTH_SAMPLE_ROWS, actions, tr};
use crate::app::tool_button;
use gpui_kit::component::{
    ActiveTheme,
    button::ButtonVariants,
    h_flex,
    menu::ContextMenuExt,
    table::{Column, ColumnSort, TableDelegate, TableState},
    v_flex,
};
use gpui_kit::{
    App, Context, Focusable, FontWeight, HighlightStyle, Pixels, SharedString, StyledText,
    TextStyle, Window, WindowTextSystem, div, prelude::*, px,
};

const SORT_ICON_SPACE: f32 = 30.;

impl TableDelegate for StringTable {
    fn row_key(&self, row: usize, _: &App) -> Option<gpui_kit::base::SelectionKey> {
        self.cells.batch.as_ref()?;
        self.original_index(row).map(Into::into)
    }
    fn context_menu(
        &mut self,
        _: usize,
        menu: gpui_kit::component::menu::PopupMenu,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> gpui_kit::component::menu::PopupMenu {
        actions::selection_menu(menu, cx.entity().downgrade(), self, false)
    }
    fn columns_count(&self, _cx: &App) -> usize {
        self.column_count()
    }

    fn rows_count(&self, _cx: &App) -> usize {
        self.visible_count()
    }

    fn column(&self, col: usize, cx: &App) -> Column {
        let (font, secondary, padding) = self.typography();
        let name = &self.columns[col];
        let mut column = Column::new(col.to_string(), name.clone());
        if self.is_row_number(col) {
            let digits = self.cells.rows.len().max(1).ilog10() + 1;
            let width = (digits as f32 * font * 0.64 + 17.).ceil().max(26.);
            return column
                .width(px(width))
                .paddings(gpui_kit::Edges::<Pixels>::default())
                .fixed_left()
                .text_center()
                .selectable(false);
        }

        let text_system = WindowTextSystem::new(cx.text_system().clone());
        let mut style = TextStyle {
            font_family: cx.theme().font_family.clone(),
            font_weight: FontWeight::SEMIBOLD,
            ..TextStyle::default()
        };
        let label_width = measure_header(&text_system, &style, name, font + 1.);
        style.font_weight = FontWeight::NORMAL;
        let type_width = self.display_type(col).map_or(0., |kind| {
            measure_header(&text_system, &style, kind, secondary).min(120. * font / 12.)
        });
        let (data_width, sort_space) = if self.cells.batch.is_some() {
            (
                (self.sample_widths[col] as f32 * 0.55).min(170. / 12.) * font,
                SORT_ICON_SPACE,
            )
        } else {
            // The field list presents metadata, where complete type and encoding names matter.
            (
                (self.sample_widths[col] as f32 * 7. + 6.).min(582.) * font / 12.,
                0.,
            )
        };
        let minimum = (label_width + padding * 2. + sort_space + 2.).ceil();
        let width = (label_width.max(type_width) + sort_space).max(data_width) + padding * 2. + 2.;
        let mut paddings = self.density.component_size().table_cell_padding();
        paddings.left = px(padding);
        paddings.right = px(padding);
        column = column
            .paddings(paddings)
            .min_width(px(minimum))
            .max_width(px(1200_f32.max(width.ceil())))
            .width(px(width.ceil()));
        if self.cells.batch.is_some() {
            column = column.sort(
                self.sort
                    .iter()
                    .find(|(index, _)| *index == col)
                    .map_or(ColumnSort::Default, |(_, sort)| *sort),
            );
        }
        if let Some(width) = self.widths.get(col) {
            column = column.width(*width);
        }
        if col <= self.effective_pin || (self.cells.batch.is_none() && col == 1) {
            column = column.fixed_left();
        }
        column
    }

    fn fit_column(
        &mut self,
        col: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> Option<Pixels> {
        if self.is_row_number(col) {
            return None;
        }
        let (font, _, _) = self.typography();
        let system = WindowTextSystem::new(cx.text_system().clone());
        let style = TextStyle {
            font_family: cx.theme().font_family.clone(),
            ..Default::default()
        };
        let mut width = 0f32;
        // Avoid shaping 100,000 strings synchronously on the UI thread.
        let stride = self.cells.rows.len().div_ceil(WIDTH_SAMPLE_ROWS).max(1);
        for i in (0..self.row_count())
            .step_by(stride)
            .chain(self.row_count().checked_sub(1))
        {
            let (value, clipped) = self.cells.display(i, col, 512);
            if clipped || value.len() > 512 {
                return Some(px(1200.));
            }
            width = width.max(measure_header(&system, &style, &value, font));
        }
        Some(px(width.ceil() + 8.))
    }

    fn th_bg(&self, col: usize, cx: &App) -> Option<gpui_kit::Background> {
        self.current_hit
            .filter(|&(_, c)| c == col)
            .map(|_| cx.theme().primary.opacity(0.12).into())
    }

    fn render_th(
        &mut self,
        col: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let (font, secondary, _) = self.typography();
        if self.is_row_number(col) {
            // Kit reserves padding for a sort icon even on the unsortable corner.
            let inset = self.density.component_size().table_cell_padding().right;
            let label = tr("grid.deselect");
            return tool_button("clear-selection")
                .ghost()
                .tab_stop(false)
                .flex_1()
                .h_full()
                .mr(-inset)
                .p_0()
                .rounded(px(0.))
                .text_size(px(font + 1.))
                .font_weight(FontWeight::SEMIBOLD)
                .label(self.columns[col].clone())
                .accessibility_label(label.clone())
                .tooltip(label)
                .on_click(cx.listener(|grid, _, window, cx| {
                    cx.stop_propagation();
                    if GridSelection::read(grid, cx) != GridSelection::None {
                        grid.focus_handle(cx).focus(window, cx);
                        grid.clear_selection(cx);
                    }
                }))
                .into_any_element();
        }
        let t = cx.theme();
        let header = v_flex()
            .justify_center()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(px(font + 1.))
                    .text_ellipsis()
                    .text_color(t.foreground)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.columns[col].clone()),
            )
            .when_some(self.display_type(col), |header, data_type| {
                header.child(
                    div()
                        .text_size(px(secondary))
                        .text_color(t.muted_foreground)
                        .text_ellipsis()
                        .child(data_type.to_string()),
                )
            });
        if self.cells.batch.is_none() {
            return header.into_any_element();
        }
        let table = cx.entity().downgrade();
        header
            .id(("field-header", col))
            .h_full()
            .context_menu(move |menu, _, cx| actions::header_menu(menu, &table, col, cx))
            .into_any_element()
    }

    fn render_td(
        &mut self,
        row: usize,
        col: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let (font, secondary, _) = self.typography();
        let Some(original) = self.original_index(row) else {
            return div().into_any_element();
        };
        let budget = self
            .widths
            .get(col)
            .map_or(0, |w| (f32::from(*w) * 4.0 / font).ceil() as usize);
        let (display_text, clipped) =
            self.cells
                .display(if col == 0 { row } else { original }, col, budget);
        let text = display_text.as_ref();
        let theme = cx.theme();
        let null = self.is_null(row, col) == Some(true);
        let boolean = self
            .column_type(col)
            .is_some_and(|kind| *kind == arrow::datatypes::DataType::Boolean);
        let row_number = self.is_row_number(col);
        let hits = self
            .matches
            .as_ref()
            .and_then(|m| m.highlights(original, col, || self.cells.full(original, col)));
        let highlight = HighlightStyle {
            background_color: Some(theme.warning.opacity(
                if self.current_hit == Some((row, col)) {
                    0.65
                } else {
                    0.36
                },
            )),
            ..Default::default()
        };
        let display = if null { "NULL" } else { text };
        let end = if clipped {
            display.strip_suffix('…').unwrap_or(display).len()
        } else {
            display.len()
        };
        let cell = h_flex()
            .when(hits.as_ref().is_some_and(|h| h[0].start >= end), |cell| {
                cell.bg(theme.warning.opacity(0.24))
            })
            .w_full()
            .min_w_0()
            .text_size(px(font))
            .when(row_number, |cell| cell.justify_center())
            .child(
                div()
                    .min_w_0()
                    .text_ellipsis()
                    .when(null || boolean, |value| {
                        let color = if null {
                            theme.muted_foreground
                        } else if text == "true" {
                            theme.success
                        } else {
                            theme.warning
                        };
                        value
                            .px_1()
                            .rounded_sm()
                            .bg(color.opacity(0.11))
                            .text_color(color)
                            .text_size(px(secondary))
                    })
                    .map(|cell| match hits {
                        Some(hits) => cell.child(
                            StyledText::new(display.to_owned()).with_highlights(
                                hits.iter()
                                    .filter(|span| span.start < end)
                                    .map(|span| span.start..span.end.min(end))
                                    .map(|range| (range, highlight))
                                    .collect::<Vec<_>>(),
                            ),
                        ),
                        None => cell.child(SharedString::new(display)),
                    }),
            );
        if row_number {
            let handle = cx.entity().downgrade();
            return cell
                .id(("row-number", row))
                .size_full()
                .cursor_default()
                .on_click(
                    cx.listener(move |grid, e: &gpui_kit::ClickEvent, window, cx| {
                        cx.stop_propagation();
                        actions::select_number(grid, row, e, window, cx);
                    }),
                )
                .context_menu(move |menu, _, cx| actions::cell_menu(menu, &handle, row, col, cx))
                .into_any_element();
        }
        let table = cx.entity().downgrade();
        cell.id(("preview-value", ((row as u64) << 32) | col as u64))
            .h_full()
            .items_center()
            .context_menu(move |menu, _, cx| actions::cell_menu(menu, &table, row, col, cx))
            .into_any_element()
    }

    fn cell_label(&self, row: usize, col: usize, _: &App) -> Option<SharedString> {
        self.full_value(row, col)
            .map(|text| SharedString::from(text.into_owned()))
    }

    fn cell_text(&self, row: usize, col: usize, _: &App) -> String {
        self.full_value(row, col).unwrap_or_default().into_owned()
    }

    fn perform_multi_sort(
        &mut self,
        columns: &[(SharedString, ColumnSort)],
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        self.sort = columns
            .iter()
            .filter_map(|(key, sort)| Some((key.parse().ok()?, *sort)))
            .collect();
        self.sort_preview(window, cx);
    }
}

fn measure_header(system: &WindowTextSystem, style: &TextStyle, text: &str, font: f32) -> f32 {
    let run = style.to_run(text.len());
    f32::from(
        system
            .layout_line(SharedString::new(text), px(font), &[run], None)
            .width,
    )
}
