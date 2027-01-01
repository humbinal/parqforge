//! Partition navigation and multi-file actions.
use super::{
    ParqForgeApp,
    appearance::Palette,
    document::{Target, TreeItem},
    tr,
};
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::{
    ActiveTheme, Disableable, Icon, IconName, Sizable, Size,
    button::{Button, ButtonVariants},
    h_flex,
    input::Input,
    list::ListItem,
    menu::PopupMenuItem,
    tree::{Tree as KitTree, TreeEntry, TreeItem as KitTreeItem, TreeState},
    v_flex,
};
use gpui_kit::{Context, FontWeight, SharedString, Window, div, prelude::*, px};

fn target_of(entry: &TreeEntry) -> Option<Target> {
    let (kind, id) = entry.item().id.split_once(':')?;
    let id = id.parse().ok()?;
    match kind {
        "file" => Some(Target::File(id)),
        "node" => Some(Target::Partition(id)),
        _ => None,
    }
}

fn file_index(entry: &TreeEntry) -> Option<usize> {
    match target_of(entry)? {
        Target::File(i) => Some(i),
        Target::Partition(_) | Target::All => None,
    }
}

fn selected_files(tree: &TreeState) -> impl Iterator<Item = usize> + '_ {
    tree.selected_indices()
        .into_iter()
        .filter_map(|ix| file_index(tree.entry(ix)?))
}

impl ParqForgeApp {
    pub(super) fn update_file_count(&mut self, cx: &mut Context<Self>) {
        let count = selected_files(self.partition_tree.read(cx)).count();
        if self.selected_files != count {
            self.selected_files = count;
            cx.notify();
        }
    }

    fn copy_paths(&self, relative: bool, window: &mut Window, cx: &mut Context<Self>) {
        let mut text = String::new();
        for index in selected_files(self.partition_tree.read(cx)) {
            let file = &self.nav.catalog.files[index];
            if !text.is_empty() {
                text.push('\n');
            }
            if relative {
                text.push_str(&file.rel);
            } else {
                text.push_str(&file.path.to_string_lossy());
            }
        }
        if !text.is_empty() {
            super::notice::copy(text, "pathbar.copied", window, cx);
        }
    }

    fn all_data_item(&self, pal: Palette, cx: &mut Context<Self>) -> ListItem {
        let selected = self.nav.current == Some(Target::All);
        let label = tr("sidebar.all");
        let n = self.nav.catalog.files.len();
        let count = if n == 1 {
            tr("sidebar.one_file")
        } else {
            rust_i18n::t!("sidebar.all_count", n => n).to_string()
        };
        let content = h_flex()
            .w_full()
            .min_w_0()
            .gap_1()
            .text_size(px(12.))
            .child(
                Icon::new(gpui_kit::assets::IconName::Database)
                    .size(px(15.))
                    .flex_shrink_0(),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_ellipsis()
                    .child(label.clone()),
            )
            .child(div().text_xs().text_color(pal.muted_fg).child(count));
        ListItem::new("all-data")
            .role(gpui_kit::Role::Button)
            .aria_selected(selected)
            .accessibility_label(label)
            .selected(selected)
            .px_2()
            .child(content)
            .on_click(cx.listener(|this, _, window, cx| {
                this.partition_tree
                    .update(cx, |tree, cx| tree.set_selected_index(None, cx));
                this.focus.focus(window, cx);
                this.select_target(Target::All, window, cx);
            }))
    }

    pub(super) fn render_sidebar(
        &self,
        width: f32,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let host = cx.entity().downgrade();
        let menu_host = host.clone();
        let current = self.nav.current;

        let tree = KitTree::new(
            &self.partition_tree,
            move |ix, entry, selected, _window, cx| {
                let label = entry.item().label.clone();
                let Some(target) = target_of(entry) else {
                    return ListItem::new(ix).disabled(true);
                };
                let icon = match target {
                    Target::File(_) | Target::All => Icon::new(IconName::File)
                        .size(px(14.))
                        .flex_shrink_0()
                        .into_any_element(),
                    Target::Partition(id) => {
                        let host = host.clone();
                        let expanded = entry.is_expanded();
                        Button::new(("toggle-node", id))
                            .tab_stop(false)
                            .ghost()
                            .with_size(Size::XSmall)
                            .size(px(16.))
                            .icon(
                                Icon::new(if expanded {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                // Align the chevron with the visible text baseline without moving its hit area.
                                .relative()
                                .top(px(1.)),
                            )
                            .accessibility_label(tr(if expanded {
                                "sidebar.collapse"
                            } else {
                                "sidebar.expand"
                            }))
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                let _ =
                                    host.update(cx, |app, cx| app.toggle_node(id, expanded, cx));
                            })
                            .into_any_element()
                    }
                };
                let host = host.clone();
                ListItem::new(ix)
                    .pl(px(8. + entry.depth() as f32 * 14.))
                    .accessibility_label(label.clone())
                    .when(current == Some(target), |item| {
                        item.confirmed(true)
                            .bg(cx.theme().list_active)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .when(selected && current != Some(target), |item| {
                        item.text_color(pal.link)
                    })
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .gap(px(if entry.is_folder() { 3. } else { 6. }))
                            .text_size(px(12.))
                            .child(icon)
                            .child(div().min_w_0().flex_1().text_ellipsis().child(label)),
                    )
                    .on_click(move |event, window, cx| {
                        let mods = event.modifiers();
                        if mods.shift || mods.secondary(cx) {
                            return;
                        }
                        // A native tree row toggles the folder. Only the chevron should do that here.
                        cx.stop_propagation();
                        let _ = host.update(cx, |this, cx| {
                            this.partition_tree.update(cx, |tree, cx| {
                                tree.focus(window, cx);
                                tree.set_selected_index(Some(ix), cx);
                            });
                            this.select_target(target, window, cx);
                        });
                    })
            },
        )
        .context_menu(move |ix, entry, mut menu, _, cx| {
            let Some(index) = file_index(entry) else {
                return menu;
            };
            let Some(app) = menu_host.upgrade() else {
                return menu;
            };
            let tree = app.read(cx).partition_tree.clone();
            if !tree.read(cx).selected_indices().contains(&ix) {
                tree.update(cx, |state, cx| state.set_selected_index(Some(ix), cx));
            }
            for (key, relative) in [
                ("sidebar.copy_paths", false),
                ("sidebar.copy_relative", true),
            ] {
                let host = menu_host.clone();
                menu = menu.item(PopupMenuItem::new(tr(key)).on_click(move |_, window, cx| {
                    let _ = host.update(cx, |app, cx| app.copy_paths(relative, window, cx));
                }));
            }
            let path = app.read(cx).nav.catalog.files[index].path.clone();
            menu.separator().item(
                PopupMenuItem::new(tr("sidebar.open_window"))
                    .on_click(move |_, window, cx| crate::windows::open_from(window, &path, cx)),
            )
        });

        let count = if self.selected_files > 1 {
            rust_i18n::t!("sidebar.selected", n => self.selected_files).to_string()
        } else {
            rust_i18n::t!("sidebar.files", n => self.nav.catalog.files.len()).to_string()
        };
        let name = self
            .source()
            .and_then(|source| source.path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (tree_icon, tree_label) = if self.all_collapsed() {
            (
                gpui_kit::assets::IconName::ChevronsUpDown,
                tr("sidebar.expand_all"),
            )
        } else {
            (
                gpui_kit::assets::IconName::ChevronsDownUp,
                tr("sidebar.collapse_all"),
            )
        };

        pal.card()
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .child(
                h_flex()
                    .gap_1()
                    .px_3()
                    .py_2()
                    .min_h(px(56.))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(pal.muted_fg)
                                    .child(tr("sidebar.dataset")),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_ellipsis()
                                    .child(name),
                            ),
                    )
                    .child(self.partition_toggle(cx)),
            )
            .child(
                div().px_2().pb_2().child(
                    Input::new(&self.file_filter)
                        .id("partition-filter")
                        .accessibility_id("partition-filter")
                        .prefix(IconName::Search)
                        .aria_label(tr("sidebar.filter"))
                        .with_size(Size::Small),
                ),
            )
            .child(div().px_1().pb_1().child(self.all_data_item(pal, cx)))
            .child(
                h_flex()
                    .w_full()
                    .gap_1()
                    .px_2()
                    .border_t_1()
                    .border_color(pal.border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(pal.muted_fg)
                            .id("partition-count")
                            .role(gpui_kit::Role::Status)
                            .aria_label(count.clone())
                            .child(count)
                            .test_support(),
                    )
                    .child(
                        super::tool_button("toggle-partition-expansion")
                            .ghost()
                            .icon(Icon::new(tree_icon))
                            .tooltip(tree_label.clone())
                            .accessibility_label(tree_label)
                            .with_size(Size::XSmall)
                            .disabled(
                                !self.file_filter.read(cx).value().trim().is_empty()
                                    || self.nav.catalog.partitions.is_empty(),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_all_collapsed(cx))),
                    ),
            )
            .child(
                div()
                    .id("partition-tree")
                    .key_context("PartitionFiles")
                    .on_action(cx.listener(|this, _: &super::PreviewTarget, window, cx| {
                        let tree = this.partition_tree.read(cx);
                        if let Some(target) = tree.selected_entry().and_then(target_of) {
                            this.select_target(target, window, cx);
                        }
                    }))
                    .on_action(cx.listener(|this, _: &super::CopyPaths, window, cx| {
                        this.copy_paths(false, window, cx)
                    }))
                    .flex_1()
                    .min_h_0()
                    .px_1()
                    .pb_1()
                    .child(tree),
            )
    }

    pub(super) fn partition_toggle(&self, cx: &mut Context<Self>) -> Button {
        let label = tr(if self.sidebar_hidden {
            "titlebar.show_sidebar"
        } else {
            "titlebar.hide_sidebar"
        });
        super::tool_button("toggle-partitions")
            .ghost()
            .with_size(Size::Small)
            .icon(if self.sidebar_hidden {
                IconName::PanelLeftOpen
            } else {
                IconName::PanelLeftClose
            })
            .tooltip(label.clone())
            .accessibility_label(label)
            .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)))
    }

    /// 显示 / 隐藏分区栏。
    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_hidden = !self.sidebar_hidden;
        cx.notify();
    }

    fn kit_tree_items(&self, items: &[TreeItem], filter: &str) -> Vec<KitTreeItem> {
        items
            .iter()
            .filter_map(|item| match item {
                TreeItem::Node(node) => {
                    let children = self.kit_tree_items(&node.children, filter);
                    (!children.is_empty()).then(|| {
                        KitTreeItem::new(
                            format!("node:{}", node.id),
                            format!("{}  ({})", node.label, node.count),
                        )
                        .expanded(if filter.is_empty() {
                            self.expanded.contains(&node.id)
                        } else {
                            !self.filtered_collapsed.contains(&node.id)
                        })
                        .children(children)
                    })
                }
                TreeItem::File(index) => {
                    let file = &self.nav.catalog.files[*index];
                    (filter.is_empty() || file.rel.to_lowercase().contains(filter))
                        .then(|| KitTreeItem::new(format!("file:{index}"), file.label.clone()))
                }
            })
            .collect()
    }

    /// 数据集、筛选或展开状态改变时才重建树，
    /// 常规滚动和选择由虚拟化组件自己管理。
    pub(super) fn sync_partition_tree(&mut self, cx: &mut Context<Self>) {
        let filter = self.file_filter.read(cx).value().trim().to_lowercase();
        let items = self.kit_tree_items(&self.nav.tree, &filter);
        let selected_id = self.nav.current.and_then(|target| match target {
            Target::All => None,
            Target::File(id) => Some(format!("file:{id}")),
            Target::Partition(id) => Some(format!("node:{id}")),
        });
        self.partition_tree.update(cx, |state, cx| {
            state.set_items(items, cx);
            let selected = selected_id
                .as_ref()
                .and_then(|id| state.index_of(&SharedString::from(id.clone())));
            state.set_selected_index(selected, cx);
        });
    }

    fn toggle_node(&mut self, id: usize, expanded: bool, cx: &mut Context<Self>) {
        let (nodes, include) = if self.file_filter.read(cx).value().trim().is_empty() {
            (&mut self.expanded, !expanded)
        } else {
            (&mut self.filtered_collapsed, expanded)
        };
        if include {
            nodes.insert(id);
        } else {
            nodes.remove(&id);
        }
        let state = self.partition_tree.read(cx);
        let selected: std::collections::HashSet<_> = state
            .selected_indices()
            .into_iter()
            .filter_map(|i| state.entry(i).map(|e| e.item().id.clone()))
            .collect();
        self.sync_partition_tree(cx);
        if !selected.is_empty() {
            self.partition_tree.update(cx, |tree, cx| {
                let rows: Vec<_> = (0..)
                    .map_while(|i| tree.entry(i))
                    .enumerate()
                    .filter_map(|(i, e)| selected.contains(&e.item().id).then_some(i))
                    .collect();
                tree.set_selected_indices(rows, cx);
            });
        }
        cx.notify();
    }

    /// 是否所有分区节点都已折叠。
    fn all_collapsed(&self) -> bool {
        !self.nav.catalog.partitions.is_empty() && self.expanded.is_empty()
    }

    /// 全部折叠 / 全部展开（在两态间切换）。
    fn toggle_all_collapsed(&mut self, cx: &mut Context<Self>) {
        if self.all_collapsed() {
            self.expanded = (0..self.nav.catalog.partitions.len()).collect();
        } else {
            self.expanded.clear();
        }
        self.sync_partition_tree(cx);
        cx.notify();
    }
}
