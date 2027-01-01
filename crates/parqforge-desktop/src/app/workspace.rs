//! Compose data, schema and metadata views with the find bar and load states.
use super::{
    ParqForgeApp, Tab,
    appearance::Palette,
    metadata::row_count_label,
    table::{Grid, StringTable},
    tr,
};
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::{
    Disableable, Icon, IconName, Selectable, Sizable, Size,
    button::ButtonVariants,
    h_flex,
    input::{self, Input},
    label::Label,
    menu::ContextMenuExt,
    scroll::ScrollbarMode,
    spinner::Spinner,
    table::DataTable,
    v_flex,
};
use gpui_kit::{AnyElement, App, Context, Entity, FontWeight, div, prelude::*, px};

impl ParqForgeApp {
    pub(super) fn render_content(&self, pal: Palette, cx: &mut Context<Self>) -> AnyElement {
        if self.load.spinner_visible() {
            return h_flex()
                .id("preview-loading")
                .role(gpui_kit::Role::Status)
                .aria_label(tr("content.loading"))
                .test_support()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .gap_2()
                .child(Spinner::new().with_size(Size::Small).color(pal.link))
                .child(
                    div()
                        .text_sm()
                        .text_color(pal.muted_fg)
                        .child(tr("content.loading")),
                )
                .into_any_element();
        }
        if let Some(err) = self.load.error() {
            return self.render_error(err, pal).into_any_element();
        }
        if self.source().is_none() {
            return v_flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .justify_center()
                .gap_4()
                .p_6()
                .child(Icon::new(IconName::File).size(px(32.)).text_color(pal.link))
                .child(
                    div()
                        .text_sm()
                        .text_center()
                        .text_color(pal.muted_fg)
                        .child(tr("content.empty")),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            super::tool_button("welcome-file")
                                .outline()
                                .icon(IconName::File)
                                .label(tr("titlebar.open_file"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_dialog(true, false, window, cx)
                                })),
                        )
                        .child(
                            super::tool_button("welcome-folder")
                                .outline()
                                .icon(IconName::Folder)
                                .label(tr("titlebar.open_dir"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_dialog(false, true, window, cx)
                                })),
                        ),
                )
                .into_any_element();
        }

        if self.load.pending() && self.pages.is_none() {
            return div().flex_1().into_any_element();
        }
        let content = match self.tab {
            Tab::Data => v_flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .when(self.find_open, |view| {
                    view.child(self.render_find_bar(pal, cx))
                })
                .child(self.render_table(&self.data_table, "tab.data"))
                .into_any_element(),
            Tab::Schema => self
                .render_table(&self.schema_view, "tab.schema")
                .into_any_element(),
            Tab::Metadata => self.render_metadata(pal, cx).into_any_element(),
        };
        if !self.load.pending() {
            return content;
        }
        // Keep the last frame visible during short switches, without accepting clicks on stale cells.
        v_flex()
            .relative()
            .flex_1()
            .min_h_0()
            .child(content)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .bg(pal.surface.opacity(0.35)),
            )
            .into_any_element()
    }

    fn render_table(&self, state: &Entity<Grid>, label: &str) -> impl IntoElement {
        let table = state.downgrade();
        let headers = table.clone();
        let menu_grid = table.clone();
        let jump = move |last: bool, cx: &mut App| {
            let _ = table.update(cx, |grid, cx| {
                let data = grid.delegate();
                if data.visible_count() == 0 || data.column_count() < 2 {
                    return;
                }
                let (row, col) = if last {
                    (data.visible_count() - 1, data.column_count() - 1)
                } else {
                    (0, 1)
                };
                grid.set_selected_cell(row, col, cx);
                grid.scroll_to_row(row, cx);
                grid.scroll_to_col(col, cx);
            });
        };
        let first = jump.clone();
        let table = state.downgrade();
        let select_all = table.clone();
        let id = if state == &self.data_table {
            "preview-grid"
        } else {
            "schema-grid"
        };
        div()
            .id(id)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .key_context("PreviewGrid")
            .on_action(move |_: &super::FirstCell, _, cx| first(false, cx))
            .on_action(move |_: &super::LastCell, _, cx| jump(true, cx))
            .on_action(move |_: &super::CopyHeaders, window, cx| {
                if let Some(grid) = headers.upgrade() {
                    StringTable::copy_headers(&grid, window, cx)
                }
            })
            .capture_action(move |_: &input::SelectAll, _, cx| {
                // Leave cell mode so the table's native SelectAll selects whole rows.
                if let Some(grid) = select_all.upgrade()
                    && grid.read(cx).selected_cell().is_some()
                {
                    grid.update(cx, |grid, cx| grid.clear_selection(cx));
                }
            })
            .capture_action(move |_: &input::Copy, window, cx| {
                if gpui_kit::base::TextSelection::has_selection(window, cx) {
                    return;
                }
                let Some(table) = table.upgrade() else { return };
                // Let DataTable encode rectangular ranges. Single values stay verbatim.
                if StringTable::native_copy(table.read(cx), cx) {
                    super::notice::copied("grid.copied", window, cx);
                    return;
                }
                cx.stop_propagation();
                StringTable::copy_selected(&table, window, cx);
            })
            .child(
                DataTable::new(state)
                    .accessibility_id(id)
                    .accessibility_label(tr(label))
                    .with_size(self.density.component_size())
                    .header_row_height(px(self.density.header_height()))
                    .bordered(true)
                    .scrollbar_mode(ScrollbarMode::Always)
                    .scrollbar_visible(true, true),
            )
            .context_menu(move |menu, window, cx| {
                if window.last_input_was_keyboard() {
                    StringTable::keyboard_menu(menu, &menu_grid, cx)
                } else {
                    menu
                }
            })
    }

    fn render_find_bar(&self, pal: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.search.read(cx).value();
        let count = self.data_table.read(cx).delegate().visible_count();
        let active = !query.is_empty() || self.lookup.options.exact;
        let pending = self.lookup.pending.is_some();
        let tool = |id: &'static str, icon: IconName, label: &str| {
            super::tool_button(id)
                .ghost()
                .with_size(Size::XSmall)
                .icon(icon)
                .tooltip(tr(label))
                .accessibility_label(tr(label))
        };
        let suffix = h_flex()
            .flex_shrink_0()
            .gap_1()
            .child(
                tool("find-case", IconName::CaseSensitive, "find.case")
                    .selected(self.lookup.options.case_sensitive)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.lookup.options.case_sensitive = !this.lookup.options.case_sensitive;
                        this.recompute_matches(cx);
                    })),
            )
            .child(
                tool("find-word", IconName::WholeWord, "find.word")
                    .selected(self.lookup.options.whole_word)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.lookup.options.exact = false;
                        this.lookup.options.whole_word = !this.lookup.options.whole_word;
                        this.recompute_matches(cx);
                    })),
            )
            .child(
                super::tool_button("find-exact")
                    .ghost()
                    .with_size(Size::XSmall)
                    .label("=")
                    .tooltip(tr("find.exact"))
                    .accessibility_label(tr("find.exact"))
                    .selected(self.lookup.options.exact)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.lookup.options.whole_word = false;
                        this.lookup.options.exact = !this.lookup.options.exact;
                        this.recompute_matches(cx);
                    })),
            )
            .when(active, |group| {
                group.child(div().text_xs().text_color(pal.muted_fg).child(if pending {
                    "…".to_owned()
                } else {
                    row_count_label(count)
                }))
            })
            .child(
                tool("find-prev", IconName::ChevronUp, "find.prev")
                    .disabled(!active || pending || count == 0)
                    .on_click(cx.listener(|this, _, _, cx| this.find_step(false, cx))),
            )
            .child(
                tool("find-next", IconName::ChevronDown, "find.next")
                    .disabled(!active || pending || count == 0)
                    .on_click(cx.listener(|this, _, _, cx| this.find_step(true, cx))),
            )
            .child(
                super::tool_button("find-close")
                    .ghost()
                    .icon(IconName::Close)
                    .tooltip(tr("find.close"))
                    .accessibility_label(tr("find.close"))
                    .with_size(Size::XSmall)
                    .on_click(cx.listener(|this, _, window, cx| this.close_find(window, cx))),
            );

        div()
            .flex_shrink_0()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(pal.border)
            .child(
                div().max_w(px(536.)).child(
                    Input::new(&self.search)
                        .id("preview-search")
                        .accessibility_id("preview-search")
                        .with_size(Size::Small)
                        .prefix(IconName::Search)
                        .aria_label(tr("find.tooltip"))
                        .suffix(suffix),
                ),
            )
    }

    /// 错误面板：醒目图标 + 标题 + 详情（替代把错误塞进表格里）。
    fn render_error(&self, msg: &str, pal: Palette) -> impl IntoElement {
        v_flex()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .gap_2()
            .p_6()
            .child(
                div()
                    .text_color(pal.danger)
                    .child(Icon::new(IconName::TriangleAlert).size(px(40.))),
            )
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal.fg)
                    .child(tr("content.error_title")),
            )
            .child(
                div()
                    .max_w(px(560.))
                    .text_sm()
                    .text_center()
                    .text_color(pal.muted_fg)
                    .child(
                        Label::new(msg.to_owned())
                            .id("error-message")
                            .selectable(true),
                    ),
            )
            .child(
                super::tool_button("copy-error")
                    .outline()
                    .icon(IconName::Copy)
                    .label(tr("content.copy_error"))
                    .on_click({
                        let msg = msg.to_string();
                        move |_, window, cx| {
                            super::notice::copy(msg.clone(), "grid.copied", window, cx);
                        }
                    }),
            )
    }
}
