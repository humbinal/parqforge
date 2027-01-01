//! Document lifecycle and asynchronous preview updates for one workbench.

use std::time::{Duration, Instant};

use gpui_kit::{
    Context, Entity, Focusable, Window, component::WindowExt, component::table::TableEvent,
    prelude::*,
};

use super::{
    ParqForgeApp, Tab,
    document::{self, Navigation, Preview, Target},
    table::{Grid, GridSelection, StringTable},
};
use crate::windows;
use parqforge_core as core;

/// Each window owns one load generation. A late timer or result may never
/// change a newer preview, including after the current document is closed.
#[derive(Default)]
pub(super) struct LoadState {
    generation: u64,
    phase: Phase,
    pub(super) elapsed_ms: u64,
}

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Waiting,
    ShowingSpinner,
    Failed(String),
}

impl LoadState {
    fn begin(&mut self) -> u64 {
        self.generation += 1;
        self.phase = Phase::Waiting;
        self.generation
    }

    fn reset(&mut self) {
        self.generation += 1;
        self.phase = Phase::Idle;
        self.elapsed_ms = 0;
    }

    fn show_spinner(&mut self, id: u64) -> bool {
        if self.generation != id || !matches!(self.phase, Phase::Waiting) {
            return false;
        }
        self.phase = Phase::ShowingSpinner;
        true
    }

    fn finish(&mut self, id: u64, elapsed_ms: u64, error: Option<&core::Error>) -> bool {
        if self.generation != id || !self.pending() {
            return false;
        }
        self.elapsed_ms = elapsed_ms;
        self.phase = match error {
            Some(err) => Phase::Failed(err.to_string()),
            None => Phase::Idle,
        };
        true
    }

    pub(super) fn pending(&self) -> bool {
        matches!(self.phase, Phase::Waiting | Phase::ShowingSpinner)
    }

    pub(super) fn spinner_visible(&self) -> bool {
        matches!(self.phase, Phase::ShowingSpinner)
    }

    pub(super) fn ready(&self) -> bool {
        matches!(self.phase, Phase::Idle)
    }

    pub(super) fn error(&self) -> Option<&str> {
        match &self.phase {
            Phase::Failed(message) => Some(message),
            _ => None,
        }
    }
}

impl ParqForgeApp {
    pub(super) fn active_file_info(&self) -> Option<&core::SchemaInfo> {
        self.pages.as_ref().map(|pages| &pages.info)
    }

    /// 打开一个路径（异步）：显示路径与 loading 态，重活在后台线程执行，完成后回填。
    /// 目录默认加载分区树的首个文件，字段和元数据随预览范围更新。
    pub(crate) fn open_source(
        &mut self,
        source: windows::Source,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = source.path.clone();
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy();
        window.set_window_title(&format!("{name} - ParqForge"));
        self.source = Some(source);
        self.load_preview(1, window, cx, move || {
            let (nav, result) = document::load_open(&path);
            (Some(nav), result)
        });
    }

    pub(super) fn select_target(
        &mut self,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.nav.current == Some(target) && self.load.error().is_none() {
            return;
        }
        let Some(source) = self.source() else { return };
        let path = source.path.clone();
        self.nav.current = Some(target);
        let catalog = self.nav.catalog.clone();
        self.load_preview(1, window, cx, move || {
            (None, document::Pages::open(catalog.source(&path, target)))
        });
    }

    pub(super) fn load_page(&mut self, page: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pages) = self.pages.clone() else {
            return;
        };
        self.load_preview(page, window, cx, move || (None, pages.read(page)));
    }

    fn load_preview(
        &mut self,
        page: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
        read: impl FnOnce() -> (Option<Navigation>, core::Result<Preview>) + Send + 'static,
    ) {
        let load_id = self.load.begin();
        #[cfg(not(target_os = "macos"))]
        self.reload_menus(cx);
        self.page = page;
        if self
            .data_table
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx)
            || self
                .schema_view
                .read(cx)
                .focus_handle(cx)
                .contains_focused(window, cx)
        {
            self.focus.focus(window, cx);
        }
        cx.notify();
        // A slow load may show progress, but a fast one should never wait for it.
        let delay = cx.background_executor().timer(Duration::from_millis(80));
        cx.spawn(async move |this, cx| {
            delay.await;
            let _ = this.update(cx, |this, cx| {
                if this.load.show_spinner(load_id) {
                    cx.notify();
                }
            });
        })
        .detach();
        let task = cx.background_executor().spawn(async move {
            let start = Instant::now();
            let result = read();
            (result, start.elapsed().as_millis() as u64)
        });
        cx.spawn_in(window, async move |this, cx| {
            let ((navigation, result), ms) = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if !this.load.finish(load_id, ms, result.as_ref().err()) {
                    return;
                }
                if let Some(nav) = navigation {
                    this.set_navigation(nav);
                    this.sync_partition_tree(cx);
                }
                let data = match result {
                    Ok(preview) => {
                        this.pages = Some(preview.pages);
                        preview.data
                    }
                    Err(_) => {
                        this.pages = None;
                        StringTable::empty()
                    }
                };
                #[cfg(not(target_os = "macos"))]
                if this.preview_ready() {
                    this.reload_menus(cx);
                }
                this.refresh_schema(window, cx);
                this.replace_preview(data, window, cx);
            });
        })
        .detach();
    }

    pub(super) fn refresh_schema(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let schema = self
            .active_file_info()
            .map(super::table::schema_table)
            .unwrap_or_else(StringTable::empty);
        self.schema_view = self.table_state(schema, window, cx);
    }

    pub(super) fn close_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx) || self.source.take().is_none() {
            return;
        }
        self.load.reset();
        self.close_find(window, cx);
        self.tab = Tab::Data;
        self.set_navigation(Navigation::default());
        self.page = 1;
        self.pages = None;
        #[cfg(not(target_os = "macos"))]
        self.reload_menus(cx);
        self.sidebar_hidden = false;
        self.inspector_open = false;
        self.resize = None;
        self.file_filter
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.sync_partition_tree(cx);
        self.schema_view = cx.new(|cx| Grid::new(StringTable::empty(), window, cx));
        self.replace_preview(StringTable::empty(), window, cx);
        window.set_window_title("ParqForge");
        self.focus.focus(window, cx);
    }

    fn set_navigation(&mut self, nav: Navigation) {
        self.nav = nav;
        self.expanded.clear();
        self.filtered_collapsed.clear();
        // Only expand the path to the initially selected file.
        let mut branch = &self.nav.tree;
        while let Some(document::TreeItem::Node(node)) = branch.first() {
            self.expanded.insert(node.id);
            branch = &node.children;
        }
    }

    fn table_state(
        &self,
        mut data: StringTable,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Grid> {
        data.set_density(self.density);
        data.host = Some(cx.entity().downgrade());
        let table = cx.new(|cx| data.into_state(window, cx));
        cx.subscribe_in(
            &table,
            window,
            |this, table, event: &TableEvent, window, cx| {
                if table != this.active_grid() {
                    return;
                }
                match event {
                    TableEvent::DoubleClickedCell(_, col) if *col != 0 => {
                        this.set_inspector_open(true, window, cx);
                    }
                    TableEvent::ColumnWidthsChanged(widths) => {
                        table.update(cx, |table, _| table.delegate_mut().widths = widths.clone());
                        cx.notify();
                    }
                    TableEvent::SelectCell(..)
                    | TableEvent::ClearSelection
                    | TableEvent::SelectRow(..)
                    | TableEvent::SelectColumn(..) => {
                        if table == &this.data_table {
                            table.update(cx, |table, cx| {
                                let single = match GridSelection::read(table, cx) {
                                    GridSelection::Cell(row, col) => Some((row, col)),
                                    _ => None,
                                };
                                table.delegate_mut().track_hit(single);
                                cx.notify();
                            });
                        }
                        this.refresh_inspector(window, cx);
                        cx.notify();
                    }
                    _ => {}
                }
            },
        )
        .detach();
        table
    }

    fn replace_preview(&mut self, data: StringTable, window: &mut Window, cx: &mut Context<Self>) {
        self.data_table = self.table_state(data, window, cx);
        self.cell_text = None;
        if self.find_open {
            self.recompute_matches(cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{LoadState, core};

    #[test]
    fn retry_clears_the_error_and_ignores_the_previous_timer() {
        let mut load = LoadState::default();
        let first = load.begin();
        let error = core::Error::EmptyDataset("empty".into());
        assert!(load.finish(first, 5, Some(&error)));
        assert_eq!(load.error(), Some(error.to_string().as_str()));
        assert!(!load.pending());
        let retry = load.begin();
        assert!(load.error().is_none());
        assert!(!load.show_spinner(first));
        assert!(load.finish(retry, 3, None));
        assert!(load.ready());
    }

    #[test]
    fn late_timers_and_results_cannot_replace_the_active_page() {
        let mut load = LoadState::default();
        let old = load.begin();
        let current = load.begin();
        assert!(!load.show_spinner(old));
        assert!(!load.finish(old, 999, None));
        assert!(load.show_spinner(current));
        assert!(load.spinner_visible());
        assert!(load.finish(current, 17, None));
        assert_eq!(load.elapsed_ms, 17);
        assert!(!load.show_spinner(current));
        assert!(load.ready());
        let pending = load.begin();
        load.reset();
        assert!(!load.finish(pending, 999, None));
        assert!(load.ready());
        assert_eq!(load.elapsed_ms, 0);
    }
}
