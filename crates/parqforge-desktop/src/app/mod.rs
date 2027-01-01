//! Desktop application state and event handling.
mod appearance;
mod document;
mod export;
mod header;
mod inspector;
mod metadata;
mod notice;
mod panes;
mod path_text;
mod preferences;
mod preview;
mod search;
mod settings;
mod shell;
mod sidebar;
mod source;
mod table;
mod workspace;

use gpui_kit::component::{
    GlobalState, WindowExt,
    input::{InputEvent, InputState, TextareaState},
    menu::AppMenuBar,
    tree::{TreeEvent, TreeState},
};
use gpui_kit::{
    App, Context, Entity, FocusHandle, Focusable, Image, ImageFormat, KeyBinding, Menu, MenuItem,
    PathPromptOptions, Window, prelude::*,
};

use std::{collections::HashSet, sync::Arc};

use crate::{
    config,
    i18n::{self, tr},
    update, windows,
};
use appearance::{Accent, ThemePref, UiDensity, apply_theme};

use panes::{PaneWidths, Resize};
use table::{Grid, GridSelection, StringTable};

/// Keep the same stable name for GPUI state and Driver selectors.
fn tool_button(id: &'static str) -> gpui_kit::component::button::Button {
    gpui_kit::component::button::Button::new(id)
        .accessibility_id(id)
        .active(|style| style.opacity(0.76))
}

gpui_kit::actions!(
    parqforge,
    [
        ExportData,
        CopyPaths,
        PreviewTarget,
        CopyHeaders,
        FirstCell,
        LastCell,
        Find,
        CloseFind,
        OpenFile,
        OpenFolder,
        CloseSource,
        CloseWindow,
        OpenSettings,
        ShowAbout
    ]
);

#[cfg(feature = "gui-profiler")]
gpui_kit::actions!(parqforge_debug, [CycleFrameOverlay]);

pub(super) fn bind_keys(cx: &mut App) {
    #[cfg(feature = "gui-profiler")]
    cx.bind_keys([KeyBinding::new(
        "ctrl-shift-f12",
        CycleFrameOverlay,
        Some("ParqForge"),
    )]);
    cx.bind_keys([
        KeyBinding::new("enter", PreviewTarget, Some("PartitionFiles")),
        KeyBinding::new("ctrl-c", CopyPaths, Some("PartitionFiles")),
        KeyBinding::new("ctrl-shift-c", CopyHeaders, Some("PreviewGrid")),
        KeyBinding::new("ctrl-home", FirstCell, Some("PreviewGrid")),
        KeyBinding::new("ctrl-end", LastCell, Some("PreviewGrid")),
        KeyBinding::new("ctrl-e", ExportData, None),
        KeyBinding::new("ctrl-f", Find, None),
        KeyBinding::new("ctrl-o", OpenFile, None),
        KeyBinding::new("ctrl-shift-o", OpenFolder, None),
        KeyBinding::new("ctrl-w", CloseSource, None),
        KeyBinding::new("ctrl-,", OpenSettings, None),
        KeyBinding::new("escape", CloseFind, Some("Input")),
        KeyBinding::new("escape", CloseFind, Some("ParqForge")),
    ]);
}

fn configure_menus(has_source: bool, preview_ready: bool, cx: &mut App) {
    let menus = [
        Menu::new(tr("menu.file")).items([
            MenuItem::action(tr("titlebar.open_file"), OpenFile),
            MenuItem::action(tr("titlebar.open_dir"), OpenFolder),
            MenuItem::separator(),
            MenuItem::action(tr("menu.export"), ExportData).disabled(!preview_ready),
            MenuItem::separator(),
            MenuItem::action(tr("menu.close_source"), CloseSource).disabled(!has_source),
            MenuItem::action(tr("menu.close_window"), CloseWindow),
        ]),
        Menu::new(tr("menu.edit")).items([
            MenuItem::action(tr("find.tooltip"), Find).disabled(!preview_ready),
            MenuItem::separator(),
            MenuItem::action(tr("titlebar.settings"), OpenSettings),
        ]),
        Menu::new(tr("menu.help")).items([MenuItem::action(tr("menu.about"), ShowAbout)]),
    ];
    #[cfg(target_os = "macos")]
    cx.set_menus(menus);
    #[cfg(not(target_os = "macos"))]
    GlobalState::global_mut(cx).set_app_menus(menus.into_iter().map(Menu::owned).collect());
}

pub(crate) fn init(cx: &mut App) {
    bind_keys(cx);
    i18n::apply_locale(&cx.global::<config::Settings>().language);
    // macOS validates menu actions against the active window's action handlers.
    #[cfg(target_os = "macos")]
    configure_menus(true, true, cx);
}

/// 标题栏 logo（构建期 build.rs 用同一套绘制代码导出，与 exe/任务栏图标同源）。
const LOGO_PNG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/logo.png"));

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Data,
    Schema,
    Metadata,
}

impl Tab {
    const ALL: [Self; 3] = [Self::Data, Self::Schema, Self::Metadata];

    fn index(self) -> usize {
        match self {
            Self::Data => 0,
            Self::Schema => 1,
            Self::Metadata => 2,
        }
    }
}

/// Workbench dialogs opened by the application menu.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    General,
    About,
}

/// 「关于」页检查更新的状态。
enum UpdateStatus {
    /// 尚未检查。
    Idle,
    /// 正在向 GitHub 查询。
    Checking,
    /// 已是最新。
    UpToDate,
    /// 发现新版本（版本号 + 发行页地址）。
    Available { version: String, url: String },
    /// 检查失败（网络不可达等）。
    Failed,
}

pub(super) struct ParqForgeApp {
    focus: FocusHandle,
    menu_bar: Entity<AppMenuBar>,
    /// 分区数据集的分区树（单文件时为空）。
    nav: document::Navigation,
    selected_files: usize,
    /// 常规视图记录展开节点，筛选视图单独记录折叠节点。
    expanded: HashSet<usize>,
    filtered_collapsed: HashSet<usize>,
    /// gpui-kit 虚拟化树的交互状态；业务树仍是唯一数据源。
    partition_tree: Entity<TreeState>,
    file_filter: Entity<InputState>,
    /// 分区栏是否隐藏（腾出空间给数据表格）。
    sidebar_hidden: bool,
    panes: PaneWidths,
    resize: Option<Resize>,
    page: usize,
    /// 打开时的路径（数据集为目录、单文件为文件）；用于顶部路径条，始终显示。
    source: Option<windows::Source>,

    tab: Tab,
    data_table: Entity<Grid>,
    schema_view: Entity<Grid>,
    pages: Option<Arc<document::Pages>>,

    load: source::LoadState,
    /// 标题栏 logo 图像（一次构建、多次复用）。
    logo: Arc<Image>,
    cell_text: Option<Entity<TextareaState>>,
    // 查找（数据页 Ctrl+F 式查找+高亮跳转）。
    find_open: bool,
    lookup: search::Search,
    search: Entity<InputState>,
    inspector_open: bool,
    // 设置。
    theme_pref: ThemePref,
    density: UiDensity,
    accent: Accent,
    /// 界面语言（规范化 locale，如 "zh-CN" / "en"）。
    language: String,
    /// 「关于」页检查更新状态。
    update_status: UpdateStatus,
}

impl ParqForgeApp {
    pub(crate) fn new(
        source: Option<windows::Source>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let data_table = cx.new(|cx| Grid::new(StringTable::empty(), window, cx));
        let schema_view = cx.new(|cx| Grid::new(StringTable::empty(), window, cx));
        // 设置：加载持久化偏好。主题默认跟随系统；语言默认中文（已在 main() 应用 locale）。
        let settings = cx.global::<config::Settings>();
        let theme_pref = ThemePref::from_str(&settings.theme);
        let density = UiDensity::from_str(&settings.density);
        let accent = Accent::from_key(&settings.accent);
        let language = i18n::normalize_locale(&settings.language).to_string();
        apply_theme(theme_pref, accent, window, cx);
        cx.observe_global_in::<config::Settings>(window, Self::sync_preferences)
            .detach();
        #[cfg(not(target_os = "macos"))]
        configure_menus(false, false, cx);
        let menu_bar = AppMenuBar::new(cx);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        cx.observe_window_appearance(window, |this, window, cx| {
            if this.theme_pref == ThemePref::System {
                apply_theme(ThemePref::System, this.accent, window, cx);
                cx.refresh_windows();
            }
        })
        .detach();

        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("find.placeholder")));
        // 输入变化即重算匹配；Enter 下一个、Shift+Enter 上一个。
        cx.subscribe(&search, |this, _, event: &InputEvent, cx| match event {
            InputEvent::Change => this.recompute_matches(cx),
            InputEvent::PressEnter { shift, .. } => this.find_step(!shift, cx),
            _ => {}
        })
        .detach();
        let partition_tree = cx.new(|cx| TreeState::new(cx).multiple(true));
        // Treat the virtualized tree as one tab stop, regardless of partition count.
        let _ = partition_tree.read(cx).focus_handle(cx).tab_stop(true);
        let selection_events = partition_tree.read(cx).selection_events().clone();
        cx.subscribe(
            &selection_events,
            |this, _, _: &gpui_kit::base::SelectionChange, cx| {
                this.update_file_count(cx);
            },
        )
        .detach();
        let file_filter =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr("sidebar.filter")));
        cx.subscribe(&file_filter, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.filtered_collapsed.clear();
                this.sync_partition_tree(cx);
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&partition_tree, |this, _, event: &TreeEvent, cx| {
            this.update_file_count(cx);
            let (id, expanded) = match event {
                TreeEvent::Expanded(id) => (id.as_str(), true),
                TreeEvent::Collapsed(id) => (id.as_str(), false),
            };
            if !this.file_filter.read(cx).value().trim().is_empty() {
                return;
            }
            if let Some(id) = id.strip_prefix("node:").and_then(|id| id.parse().ok()) {
                if expanded {
                    this.expanded.insert(id);
                } else {
                    this.expanded.remove(&id);
                }
                cx.notify();
            }
        })
        .detach();
        let mut this = Self {
            focus,
            menu_bar,
            nav: Default::default(),
            selected_files: 0,
            expanded: HashSet::new(),
            filtered_collapsed: HashSet::new(),
            partition_tree,
            file_filter,
            sidebar_hidden: false,
            panes: PaneWidths::default(),
            resize: None,
            page: 1,
            source: None,

            tab: Tab::Data,
            data_table,
            schema_view,
            pages: None,

            load: Default::default(),
            logo: Arc::new(Image::from_bytes(ImageFormat::Png, LOGO_PNG.to_vec())),
            cell_text: None,
            find_open: false,
            lookup: Default::default(),
            search,

            inspector_open: false,
            theme_pref,
            density,
            accent,
            language,
            update_status: UpdateStatus::Idle,
        };
        if let Some(source) = source {
            this.open_source(source, window, cx);
        }
        this
    }

    pub(crate) fn source(&self) -> Option<&windows::Source> {
        self.source.as_ref()
    }

    #[cfg(not(target_os = "macos"))]
    fn reload_menus(&self, cx: &mut App) {
        // AppMenuBar snapshots the shared menu definitions into this window.
        configure_menus(self.source.is_some(), self.preview_ready(), cx);
        self.menu_bar.update(cx, |bar, cx| bar.reload(cx));
    }

    fn preview_ready(&self) -> bool {
        self.load.ready() && self.pages.is_some()
    }

    /// 打开/关闭查找条；打开时聚焦输入框，关闭时清除高亮与匹配。
    fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.preview_ready() || window.has_active_dialog(cx) {
            return;
        }
        self.find_open = true;
        self.set_tab(Tab::Data, window, cx);
        self.search.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.find_open {
            return;
        }
        self.find_open = false;
        self.lookup.options = Default::default();
        self.search
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.recompute_matches(cx);
        if self.tab == Tab::Data && self.source.is_some() && !self.load.pending() {
            self.data_table.read(cx).focus_handle(cx).focus(window, cx);
        } else {
            self.focus.focus(window, cx);
        }
    }

    fn open_dialog(
        &mut self,
        files: bool,
        directories: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files,
            directories,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update_in(cx, |_, window, cx| {
                    windows::open_from(window, &path, cx);
                });
            }
        })
        .detach();
    }

    fn set_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            self.refresh_inspector(window, cx);
            cx.notify();
        }
    }

    fn active_grid(&self) -> &Entity<Grid> {
        if self.tab == Tab::Schema {
            &self.schema_view
        } else {
            &self.data_table
        }
    }

    fn active_selection(&self, cx: &App) -> GridSelection {
        if self.load.ready() && self.tab != Tab::Metadata {
            GridSelection::read(self.active_grid().read(cx), cx)
        } else {
            GridSelection::None
        }
    }

    /// 检查更新：后台线程查询 GitHub 最新稳定版，完成后回填「关于」页状态。
    fn check_update(&mut self, cx: &mut Context<Self>) {
        if matches!(self.update_status, UpdateStatus::Checking) {
            return;
        }
        self.update_status = UpdateStatus::Checking;
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { update::check_latest() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.update_status = match result {
                    Ok(latest) if update::is_newer(&latest.version, update::current_version()) => {
                        UpdateStatus::Available {
                            version: latest.version,
                            url: latest.url,
                        }
                    }
                    Ok(_) => UpdateStatus::UpToDate,
                    Err(_) => UpdateStatus::Failed,
                };
                cx.notify();
            });
        })
        .detach();
    }
}
