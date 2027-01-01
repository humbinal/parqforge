//! Selected-cell details.
use super::{
    ParqForgeApp, Tab,
    appearance::Palette,
    metadata::{group_int, range_label, selected_rows_label},
    table::{GridSelection, StringTable},
    tr,
};
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::{
    Icon, IconName, Sizable, Size, button::ButtonVariants, h_flex, input::Textarea, label::Label,
    popover::Popover, scroll::ScrollableElement, v_flex,
};
use gpui_kit::{Anchor, Context, FontWeight, Window, div, prelude::*, px};

impl ParqForgeApp {
    pub(super) fn set_inspector_open(
        &mut self,
        open: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.inspector_open != open {
            self.inspector_open = open;
            self.refresh_inspector(window, cx);
            cx.notify();
        }
    }

    pub(super) fn refresh_inspector(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Avoid allocating a read-only editor for every click while the pane is closed.
        if !self.inspector_open {
            self.cell_text = None;
            return;
        }
        let table = self.active_grid().read(cx);
        let GridSelection::Cell(row, col) = self.active_selection(cx) else {
            // Dragging a range emits SelectCell for every new lead. No Arrow formatting here.
            self.cell_text = None;
            return;
        };
        let Some(value) = table.delegate().full_value(row, col) else {
            self.cell_text = None;
            return;
        };
        let text = value.into_owned();
        if let Some(state) = &self.cell_text {
            // set_value resets the scroll position, selection and undo history.
            state.update(cx, |state, cx| state.set_value(text, window, cx));
        } else {
            self.cell_text = Some(cx.new(|cx| {
                let mut state = super::TextareaState::new(window, cx).default_value(text);
                state.set_readonly(true, cx);
                state
            }));
        }
    }

    fn selection_summary(
        &self,
        label: String,
        range: Option<(std::ops::Range<usize>, std::ops::Range<usize>)>,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let grid = self.active_grid().clone();
        let action = if range.is_some() {
            "grid.range"
        } else {
            "grid.rows"
        };
        let mut details = v_flex().flex_1().min_h_0().gap_1();
        let mut title = label.clone();
        if let Some((rows, cols)) = range {
            // Bound work for wide selections, including during a drag.
            const LIMIT: usize = 12;
            let extra = cols.len().saturating_sub(LIMIT);
            let data = grid.read(cx).delegate();
            title = rust_i18n::t!(
                "inspector.dimensions",
                rows => group_int(rows.len()),
                cols => group_int(cols.len())
            )
            .to_string();
            let count = rust_i18n::t!("inspector.cells", n => group_int(rows.len() * cols.len()));
            let row_label = if rows.len() == 1 {
                rust_i18n::t!("inspector.row", n => group_int(rows.end))
            } else {
                rust_i18n::t!("inspector.row_range", start => group_int(rows.start+1), end => group_int(rows.end))
            };
            details = details
                .child(div().text_sm().child(count.to_string()))
                .child(div().text_sm().child(row_label.to_string()))
                .child(
                    div()
                        .mt_2()
                        .text_xs()
                        .text_color(pal.muted_fg)
                        .child(tr("inspector.fields")),
                )
                .children(cols.take(LIMIT).map(|col| {
                    let field = data.column_name(col).to_owned();
                    div().text_sm().text_ellipsis().child(field)
                }))
                .when(extra > 0, |v| {
                    let more = rust_i18n::t!("inspector.more", n => group_int(extra));
                    v.child(
                        div()
                            .text_xs()
                            .text_color(pal.muted_fg)
                            .child(more.to_string()),
                    )
                });
        }
        v_flex()
            .flex_1()
            .min_h_0()
            .p_3()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .text_color(pal.muted_fg)
                    .child(tr("inspector.selection")),
            )
            .child(
                div()
                    .id("selection-summary")
                    .role(gpui_kit::Role::Status)
                    .aria_label(label)
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title)
                    .test_support(),
            )
            .child(details.overflow_y_scrollbar())
            .child(
                super::tool_button("copy-selection")
                    .outline()
                    .icon(IconName::Copy)
                    .label(tr(action))
                    .with_size(Size::Small)
                    .on_click(move |_, window, cx| StringTable::copy_selected(&grid, window, cx)),
            )
    }

    pub(super) fn render_inspector(
        &self,
        width: f32,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let header = h_flex()
            .h(px(42.))
            .flex_shrink_0()
            .items_center()
            .px_3()
            .border_b_1()
            .border_color(pal.border)
            .child(
                div()
                    .flex_1()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("inspector.title")),
            )
            .child(
                super::tool_button("close-inspector")
                    .ghost()
                    .icon(IconName::Close)
                    .tooltip(tr("inspector.hide"))
                    .accessibility_label(tr("inspector.hide"))
                    .with_size(Size::XSmall)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.set_inspector_open(false, window, cx)
                    })),
            );

        let section_label = |key: &str| div().text_xs().text_color(pal.muted_fg).child(tr(key));
        let body = match self.active_selection(cx) {
            GridSelection::Range { rows, cols } => self
                .selection_summary(
                    range_label(rows.len(), cols.len()),
                    Some((rows, cols)),
                    pal,
                    cx,
                )
                .into_any_element(),
            GridSelection::Rows(n) => self
                .selection_summary(selected_rows_label(n), None, pal, cx)
                .into_any_element(),
            GridSelection::Cell(row, col) => {
                // Each schema row describes one field, whereas each data column does.
                let field = if self.tab == Tab::Schema {
                    row
                } else {
                    col - 1
                };
                let meta = self
                    .active_file_info()
                    .and_then(|info| info.columns.get(field));
                let col = meta.map(|m| m.name.clone()).unwrap_or_else(|| {
                    self.active_grid()
                        .read(cx)
                        .delegate()
                        .column_name(col)
                        .to_owned()
                });
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        v_flex()
                            .flex_1()
                            .min_h_0()
                            .px_3()
                            .py_3()
                            .gap_2()
                            .child(
                                h_flex()
                                    .w_full()
                                    .flex_shrink_0()
                                    .justify_between()
                                    .gap_1()
                                    .child(section_label("inspector.selected"))
                                    .child(
                                        super::tool_button("copy-cell")
                                            .outline()
                                            .icon(IconName::Copy)
                                            .label(tr("cell.copy"))
                                            .with_size(Size::Small)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                super::StringTable::copy_selected(
                                                    this.active_grid(),
                                                    window,
                                                    cx,
                                                );
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .id("inspector-value")
                                    .flex_1()
                                    .min_h_0()
                                    .w_full()
                                    .overflow_hidden()
                                    .when_some(self.cell_text.as_ref(), |region, state| {
                                        region.child(
                                            Textarea::new(state)
                                                .readonly(true)
                                                .bordered(false)
                                                .appearance(false)
                                                .accessibility_id("cell-value")
                                                .aria_label(tr("inspector.selected"))
                                                .with_size(Size::Small)
                                                .h(gpui_kit::relative(1.))
                                                .text_sm()
                                                .line_height(px(20.)),
                                        )
                                    }),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_shrink_0()
                            .border_t_1()
                            .border_color(pal.border)
                            .px_3()
                            .py_2()
                            .gap_0p5()
                            .text_xs()
                            .child(
                                section_label("inspector.column_info")
                                    .font_weight(FontWeight::SEMIBOLD),
                            )
                            .child(self.about_row(tr("schema.name"), col, pal))
                            .when_some(meta, |properties, column| {
                                properties
                                    .child(inspector_type_row(column, pal))
                                    .child(self.about_row(
                                        tr("inspector.nullable"),
                                        crate::i18n::nullable_label(column.nullable),
                                        pal,
                                    ))
                                    .when_some(column.compression.clone(), |properties, value| {
                                        properties.child(self.about_row(
                                            tr("inspector.compression"),
                                            value,
                                            pal,
                                        ))
                                    })
                            }),
                    )
                    .into_any_element()
            }
            _ => v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .p_4()
                .text_center()
                .text_sm()
                .text_color(pal.muted_fg)
                .child(Icon::new(IconName::LayoutDashboard).size(px(28.)))
                .child(tr("inspector.empty"))
                .into_any_element(),
        };

        pal.card()
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .child(header)
            .child(body)
    }
}

fn inspector_type_row(column: &parqforge_core::ColumnInfo, pal: Palette) -> impl IntoElement {
    let mut details = vec![
        format!("{}: {}", tr("inspector.type"), column.display_type),
        format!("Arrow: {}", column.arrow_type),
    ];
    if let Some(physical) = &column.physical_type {
        details.push(format!("{}: {physical}", tr("inspector.physical_type")));
    }
    if let Some(logical) = &column.logical_type {
        details.push(format!("{}: {logical}", tr("inspector.logical_type")));
    }

    h_flex()
        .w_full()
        .gap_1()
        .child(
            div()
                .flex_shrink_0()
                .text_color(pal.muted_fg)
                .child(tr("inspector.type")),
        )
        .child(
            div().min_w_0().flex_1().text_right().text_ellipsis().child(
                Label::new(column.display_type.clone())
                    .id("inspector-type")
                    .selectable(true),
            ),
        )
        .child(
            Popover::new("inspector-type-details")
                .anchor(Anchor::BottomRight)
                .trigger(
                    super::tool_button("show-type-details")
                        .ghost()
                        .icon(IconName::Info)
                        .with_size(Size::XSmall)
                        .tooltip(tr("inspector.type_details"))
                        .accessibility_label(tr("inspector.type_details")),
                )
                .content(move |_, _, _| {
                    v_flex()
                        .w(px(320.))
                        .max_h(px(260.))
                        .gap_1()
                        .text_xs()
                        .children(details.iter().cloned().enumerate().map(|(i, line)| {
                            Label::new(line).id(("type-detail", i)).selectable(true)
                        }))
                        .overflow_y_scrollbar()
                }),
        )
}
