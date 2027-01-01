//! Source path, tab strip and page controls.
use super::{ParqForgeApp, Tab, appearance::Palette, path_text::PathText, table::StringTable, tr};
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::{
    Disableable, Icon, IconName, Selectable, Sizable, Size,
    button::ButtonVariants,
    h_flex,
    tab::{Tab as KitTab, TabBar},
    toolbar::Toolbar,
    v_flex,
};
use gpui_kit::{Context, div, prelude::*, px};

fn path_copy(id: &'static str, group: &'static str, path: &str) -> impl IntoElement {
    let path = path.to_owned();
    div()
        .invisible()
        .group_hover(group, |style| style.visible())
        .child(
            super::tool_button(id)
                .tab_stop(false)
                .ghost()
                .with_size(Size::XSmall)
                .icon(IconName::Copy)
                .accessibility_label(tr("pathbar.copy"))
                .tooltip(tr("pathbar.copy"))
                .on_click(move |_, window, cx| {
                    super::notice::copy(path.clone(), "pathbar.copied", window, cx);
                }),
        )
}

impl ParqForgeApp {
    pub(super) fn render_file_header(
        &self,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let source = self.source().map(|source| source.path.to_string_lossy());
        let source = source.as_deref().unwrap_or_default();
        let all = self.nav.current == Some(super::document::Target::All);
        let all_label = tr("sidebar.all");
        let selected = self
            .nav
            .current
            .and_then(|t| self.nav.catalog.relative_path(t))
            .or_else(|| all.then_some(all_label.as_str()));
        let restore = !self.nav.tree.is_empty() && self.sidebar_hidden;
        let has_tree = !self.nav.tree.is_empty();
        let path_line_height = px(14.);
        let path_row = || {
            h_flex()
                .min_w_0()
                .items_center()
                .gap_1p5()
                .text_xs()
                .line_height(path_line_height)
        };

        pal.card()
            .flex_shrink_0()
            .min_h(px(58.))
            .px_3()
            .py_2()
            .gap_2()
            .flex_row()
            .items_center()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        path_row()
                            .id("source-path")
                            .group("source-path")
                            .text_color(pal.muted_fg)
                            .child(
                                Icon::new(if has_tree {
                                    IconName::Folder
                                } else {
                                    IconName::File
                                })
                                .size(path_line_height)
                                .flex_shrink_0(),
                            )
                            .child(div().min_w_0().flex_1().child(PathText::new(source)))
                            .child(path_copy("copy-source-path", "source-path", source)),
                    )
                    .when_some(selected, |paths, path| {
                        paths.child(
                            path_row()
                                .id("partition-path")
                                // Keep the row aligned even when All has no copy button.
                                .min_h_5()
                                .group("partition-path")
                                .when(restore, |row| row.child(self.partition_toggle(cx)))
                                .child(
                                    (if all {
                                        Icon::new(gpui_kit::assets::IconName::Database)
                                    } else if matches!(
                                        self.nav.current,
                                        Some(super::document::Target::Partition(_))
                                    ) {
                                        Icon::new(IconName::Folder)
                                    } else {
                                        Icon::new(IconName::File)
                                    })
                                    .size(path_line_height)
                                    .flex_shrink_0()
                                    .text_color(pal.muted_fg),
                                )
                                .child(div().min_w_0().flex_1().child(PathText::new(path)))
                                .when(!all, |row| {
                                    row.child(path_copy(
                                        "copy-partition-path",
                                        "partition-path",
                                        path,
                                    ))
                                }),
                        )
                    }),
            )
            .child(
                Toolbar::new("file-actions")
                    .with_size(Size::Small)
                    .child(
                        super::tool_button("find")
                            .outline()
                            .icon(IconName::Search)
                            .label(tr("find.action"))
                            .tooltip(tr("find.tooltip"))
                            .accessibility_label(tr("find.tooltip"))
                            .disabled(!self.preview_ready())
                            .selected(self.find_open && self.tab == Tab::Data)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_find(window, cx)),
                            ),
                    )
                    .child(
                        super::tool_button("toggle-inspector")
                            .outline()
                            .icon(IconName::PanelRight)
                            .label(tr("inspector.action"))
                            .tooltip(tr("inspector.title"))
                            .accessibility_label(tr("inspector.title"))
                            .selected(self.inspector_open)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.set_inspector_open(!this.inspector_open, window, cx)
                            })),
                    ),
            )
    }

    pub(super) fn render_workspace_header(
        &self,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let total = self.active_file_info().map_or(0, |info| info.num_rows);
        let entity = cx.entity().downgrade();
        let tabs = TabBar::new("workspace-tabs")
            .underline()
            .with_size(Size::Small)
            // Cover the kit's baseline before it paints the selected tab indicator.
            .prefix(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(1.))
                    .bg(pal.surface),
            )
            .selected_index(self.tab.index())
            .children(["tab.data", "tab.schema", "tab.metadata"].map(|key| {
                let label = tr(key);
                KitTab::new()
                    .aria_label(label.clone())
                    .child(div().id(key).px(px(2.)).child(label).test_support())
            }))
            .on_click(move |index, window, cx| {
                let _ = entity.update(cx, |this, cx| this.set_tab(Tab::ALL[*index], window, cx));
            });

        h_flex()
            .h(px(40.))
            .w_full()
            .flex_shrink_0()
            .items_center()
            .px_2()
            .child(div().flex_1().min_w_0().child(tabs))
            .when(
                self.tab == Tab::Data && !self.load.pending() && total > super::document::PAGE_ROWS,
                |bar| {
                    bar.child(
                        gpui_kit::component::pagination::Pagination::new("preview-pages")
                            .total_pages(total.div_ceil(super::document::PAGE_ROWS))
                            .current_page(self.page)
                            .compact()
                            .with_size(Size::Small)
                            .on_click(cx.listener(|this, page: &usize, window, cx| {
                                if *page != this.page {
                                    this.load_page(*page, window, cx);
                                }
                            })),
                    )
                },
            )
            .when(
                self.tab == Tab::Schema
                    && self.load.ready()
                    && self.schema_view.read(cx).delegate().row_count() > 0,
                |bar| {
                    bar.child(
                        super::tool_button("copy-schema")
                            .ghost()
                            .icon(IconName::Copy)
                            .label(tr("schema.copy_all"))
                            .accessibility_label(tr("schema.copy_all"))
                            .with_size(Size::Small)
                            .on_click(cx.listener(|this, _, window, cx| {
                                StringTable::copy_all(&this.schema_view, window, cx)
                            })),
                    )
                },
            )
            .child(
                super::tool_button("toggle-density")
                    .ghost()
                    .icon(IconName::Menu)
                    .label(tr(self.density.label_key()))
                    .tooltip(tr("settings.density"))
                    .with_size(Size::Small)
                    .on_click(
                        cx.listener(|this, _, _, cx| this.set_density(this.density.toggled(), cx)),
                    ),
            )
    }
}
