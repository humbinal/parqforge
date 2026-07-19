//! ParqForge Desktop GUI 入口（Windows 优先，gpui）。
//!
//! 无边框窗口（自绘标题栏）：
//!   - 标题栏：左=logo+打开文件/目录，中=居中应用名，右=设置+最小化/最大化/关闭。
//!   - 打开分区目录时左侧按分区分组显示文件，点击某文件才加载其内容（避免一次性载入整表）。
//!   - 内容区顶部显示打开路径（长路径换行）；分 Tab：数据表格 / 元信息(Schema+摘要)。
//!   - 设置面板（左侧分类导航 + 右侧内容）：通用（主题 / 语言）、关于。
//!   - 打开方式：命令行参数 / 拖放 / 对话框。文件关联由安装器（MSI）在系统层注册，应用内不再管理。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod i18n;
mod update;

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use i18n::tr;

// 词典 locales/app.yaml 编译期内嵌；默认（回退）语言 zh-CN。
rust_i18n::i18n!("locales", fallback = "zh-CN");

use gpui::{
    AnyElement, App, Bounds, ClipboardItem, Context, CursorStyle, Entity, ExternalPaths,
    FontWeight, Hsla, Image, ImageFormat, KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PathPromptOptions, ScrollHandle, SharedString, Window, WindowBounds,
    WindowControlArea, WindowOptions, div, img, prelude::*, px, rgb, rgba, size,
};
use gpui_component::{
    ActiveTheme, Disableable, Icon, IconName, Root, Selectable, Sizable, Size, Theme, ThemeMode,
    TitleBar,
    button::{Button, ButtonVariants},
    h_flex,
    input::{Input, InputEvent, InputState},
    scroll::{Scrollbar, ScrollbarShow},
    spinner::Spinner,
    table::{Column, DataTable, TableDelegate, TableState},
    v_flex,
};
use parqforge_core as core;

// 键盘动作：Ctrl+F 开关查找；Esc 关闭查找。
gpui::actions!(parqforge, [ToggleFind, CloseFind]);

/// 单次加载的最大行数；超过此限制的大文件会显示截断提示。
const MAX_ROWS: usize = 100_000;

/// 项目主页（设置「关于」页展示与跳转）。
const REPO_URL: &str = "https://github.com/humbinal/parqforge";

/// 标题栏 logo（构建期 build.rs 用同一套绘制代码导出，与 exe/任务栏图标同源）。
const LOGO_PNG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/logo.png"));

// ---------- 通用字符串表格委托（数据 Tab 与 Schema Tab 复用）----------

struct StringTable {
    columns: Vec<String>,
    rows: Vec<Vec<String>>,
    /// 各列按内容自适应的像素宽度。
    widths: Vec<f32>,
    /// 当前查找关键词（小写）；命中单元格高亮。
    query: Option<String>,
    /// 第 0 列是否为行号列（"#"），用于钉列与列数统计。
    has_index: bool,
}

impl StringTable {
    fn build(columns: Vec<String>, rows: Vec<Vec<String>>) -> Self {
        let widths = compute_widths(&columns, &rows);
        StringTable {
            columns,
            rows,
            widths,
            query: None,
            has_index: false,
        }
    }

    /// 在最左加一列 "#" 行号（从 1 开始），用于数据表。
    fn build_with_index(columns: Vec<String>, rows: Vec<Vec<String>>) -> Self {
        let mut cols = Vec::with_capacity(columns.len() + 1);
        cols.push("#".to_string());
        cols.extend(columns);
        let rows = rows
            .into_iter()
            .enumerate()
            .map(|(i, r)| {
                let mut nr = Vec::with_capacity(r.len() + 1);
                nr.push((i + 1).to_string());
                nr.extend(r);
                nr
            })
            .collect();
        let mut t = Self::build(cols, rows);
        t.has_index = true;
        t
    }

    fn empty() -> Self {
        Self::build(Vec::new(), Vec::new())
    }
}

/// 依据表头与单元格内容计算每列显示宽度（CJK 双宽），换算为像素并夹到 [56, 600]。
fn compute_widths(columns: &[String], rows: &[Vec<String>]) -> Vec<f32> {
    use unicode_width::UnicodeWidthStr;
    columns
        .iter()
        .enumerate()
        .map(|(j, name)| {
            let mut w = name.width();
            for r in rows {
                if let Some(c) = r.get(j) {
                    w = w.max(c.width());
                }
            }
            (w as f32 * 7.0 + 22.0).clamp(56.0, 600.0)
        })
        .collect()
}

impl TableDelegate for StringTable {
    fn columns_count(&self, _cx: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _cx: &App) -> usize {
        self.rows.len()
    }

    fn column(&self, col_ix: usize, _cx: &App) -> Column {
        let name = self.columns[col_ix].clone();
        let w = self.widths.get(col_ix).copied().unwrap_or(160.0);
        let col = Column::new(name.clone(), name).width(px(w));
        // 行号列钉在左侧，横向滚动时保持可见。
        if self.has_index && col_ix == 0 {
            col.fixed_left()
        } else {
            col
        }
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _window: &mut Window,
        _cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let text = self
            .rows
            .get(row_ix)
            .and_then(|r| r.get(col_ix))
            .cloned()
            .unwrap_or_default();
        // 查找命中的单元格加琥珀色高亮背景。
        let hit = self
            .query
            .as_ref()
            .is_some_and(|q| text.to_lowercase().contains(q));
        div()
            .px_2()
            .text_sm()
            .when(hit, |d| d.bg(rgba(0xE0B84A66)))
            .child(SharedString::from(text))
    }
}

/// 单文件读取结果。
struct FileLoad {
    data: StringTable,
    /// 文件真实总行数（未按 MAX_ROWS 截断）。
    total_rows: usize,
    /// 文件字节大小。
    file_size: u64,
    info: Option<core::SchemaInfo>,
    error: Option<String>,
}

/// 由 core 读取一个文件，构建数据表 + 元信息 + 真实总行数 + 文件大小。
fn load_file(path: &str) -> FileLoad {
    let file_size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    match load_inner(path) {
        Ok((data, total_rows, info)) => FileLoad {
            data,
            total_rows,
            file_size,
            info: Some(info),
            error: None,
        },
        Err(e) => FileLoad {
            data: StringTable::empty(),
            total_rows: 0,
            file_size,
            info: None,
            error: Some(format!("{path}: {e}")),
        },
    }
}

/// 主题偏好：跟随系统 / 浅色 / 深色。
#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemePref {
    System,
    Light,
    Dark,
}

impl ThemePref {
    fn as_str(self) -> &'static str {
        match self {
            ThemePref::System => "system",
            ThemePref::Light => "light",
            ThemePref::Dark => "dark",
        }
    }

    fn from_str(s: &str) -> Self {
        match s.trim() {
            "light" => ThemePref::Light,
            "dark" => ThemePref::Dark,
            _ => ThemePref::System,
        }
    }

    /// 主题选项的 i18n 文案键。
    fn label_key(self) -> &'static str {
        match self {
            ThemePref::System => "theme.system",
            ThemePref::Light => "theme.light",
            ThemePref::Dark => "theme.dark",
        }
    }
}

/// 应用主题偏好到全局 Theme。
fn apply_theme(pref: ThemePref, window: &mut Window, cx: &mut App) {
    match pref {
        ThemePref::System => Theme::sync_system_appearance(Some(window), cx),
        ThemePref::Light => Theme::change(ThemeMode::Light, Some(window), cx),
        ThemePref::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
    }
}

/// 字节大小转人类可读（B / KB / MB / GB）。
fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[i])
    }
}

fn load_inner(path: &str) -> core::Result<(StringTable, usize, core::SchemaInfo)> {
    let src = core::open(path)?;
    let total_rows = core::row_count(&src)?;
    let batch = core::read_head(&src, total_rows.min(MAX_ROWS))?;
    let data =
        StringTable::build_with_index(batch.column_names(), core::batches_to_rows(&batch.batches)?);
    let info = core::schema_info(&src)?;
    Ok((data, total_rows, info))
}

/// 千分位分组，便于阅读大数字。
fn group_int(n: usize) -> String {
    let s = n.to_string();
    let len = s.len();
    let mut out = String::with_capacity(len + len / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// 由元信息构建 Schema 表格数据（列名/类型/可空/来源/压缩/编码）。
fn schema_table(info: &core::SchemaInfo) -> StringTable {
    let columns = [
        "column",
        "type",
        "nullable",
        "kind",
        "compression",
        "encodings",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let rows = info
        .columns
        .iter()
        .map(|c| {
            vec![
                c.name.clone(),
                c.arrow_type.clone(),
                c.nullable.to_string(),
                if c.is_partition { "partition" } else { "data" }.to_string(),
                c.compression.clone().unwrap_or_default(),
                c.encodings.clone().unwrap_or_default(),
            ]
        })
        .collect();
    StringTable::build(columns, rows)
}

// ---------- 视图状态 ----------

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Data,
    Schema,
}

/// 设置面板的分类（左侧导航）。新增设置分类只需在此加一项并在渲染处补一个分支。
#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    General,
    About,
}

impl SettingsTab {
    /// 左侧导航顺序与对应标题 i18n 键。
    const ALL: [(SettingsTab, &'static str); 2] = [
        (SettingsTab::General, "settings.section.general"),
        (SettingsTab::About, "settings.section.about"),
    ];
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

/// 分区下的一个文件。
struct SidebarFile {
    /// 绝对路径。
    path: String,
    /// 相对分区目录的展示名（已去掉 k=v 分区段），如 `00/xxx.parquet`。
    label: String,
    /// 相对数据集根目录的完整路径（含 k=v），用于路径条面包屑。
    rel: String,
    /// 全局唯一索引（用于选中高亮）。
    index: usize,
}

/// 分区树节点：一层 `k=v` 分区。
struct PartitionNode {
    /// 折叠状态用的唯一 id。
    id: usize,
    /// 该层分区标签，如 `date=2026-07-12` 或 `region=us`。
    label: String,
    /// 子树内文件数。
    count: usize,
    children: Vec<TreeItem>,
}

/// 侧栏树的一项：分区节点或叶子文件。
enum TreeItem {
    Node(PartitionNode),
    File(SidebarFile),
}

/// 按索引路径取到某层的子项 Vec 的可变引用（标准的可变树遍历）。
fn navigate_mut<'a>(root: &'a mut Vec<TreeItem>, path: &[usize]) -> &'a mut Vec<TreeItem> {
    let mut v = root;
    for &i in path {
        v = match &mut v[i] {
            TreeItem::Node(n) => &mut n.children,
            TreeItem::File(_) => unreachable!("路径应指向分区节点"),
        };
    }
    v
}

/// 按分区层级把数据集文件构建成树：同一父分区（如 `date=X`）下嵌套其子分区（如 `region=Y`），
/// 叶子为文件。返回 (树, 分区节点总数, 文件总数)。
fn build_tree(ds: &core::Dataset) -> (Vec<TreeItem>, usize, usize) {
    let mut root: Vec<TreeItem> = Vec::new();
    let mut node_id = 0usize;
    for (index, f) in ds.files.iter().enumerate() {
        let flabel = within_partition_label(&ds.root, &f.path);
        let rel = f
            .path
            .strip_prefix(&ds.root)
            .unwrap_or(&f.path)
            .to_string_lossy()
            .replace('\\', "/");

        // 沿分区层级下探，逐层查找/创建节点。
        let mut path: Vec<usize> = Vec::new();
        for (k, v) in &f.partition_values {
            let label = format!("{k}={v}");
            let cur = navigate_mut(&mut root, &path);
            let idx = cur
                .iter()
                .position(|it| matches!(it, TreeItem::Node(n) if n.label == label))
                .unwrap_or_else(|| {
                    cur.push(TreeItem::Node(PartitionNode {
                        id: node_id,
                        label,
                        count: 0,
                        children: Vec::new(),
                    }));
                    node_id += 1;
                    cur.len() - 1
                });
            if let TreeItem::Node(n) = &mut cur[idx] {
                n.count += 1; // 该文件计入此祖先节点
            }
            path.push(idx);
        }

        navigate_mut(&mut root, &path).push(TreeItem::File(SidebarFile {
            path: f.path.to_string_lossy().into_owned(),
            label: flabel,
            rel,
            index,
        }));
    }
    (root, node_id, ds.files.len())
}

/// 在树中按全局索引查找文件相对路径。
fn find_file_rel(items: &[TreeItem], index: usize) -> Option<String> {
    for it in items {
        match it {
            TreeItem::File(f) if f.index == index => return Some(f.rel.clone()),
            TreeItem::Node(n) => {
                if let Some(r) = find_file_rel(&n.children, index) {
                    return Some(r);
                }
            }
            _ => {}
        }
    }
    None
}

/// 文件相对分区目录的路径（去掉所有 `k=v` 目录段，保留其余子路径与文件名）。
fn within_partition_label(root: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(root).unwrap_or(path);
    rel.components()
        .filter_map(|c| match c {
            std::path::Component::Normal(os) => {
                let s = os.to_string_lossy();
                if s.contains('=') {
                    None
                } else {
                    Some(s.into_owned())
                }
            }
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

#[derive(Clone, Copy)]
struct Palette {
    bg: Hsla,
    fg: Hsla,
    muted: Hsla,
    muted_fg: Hsla,
    border: Hsla,
    popover: Hsla,
    accent: Hsla,
    /// 链接文字色（可读的强调前景色，区别于用作背景的 accent）。
    link: Hsla,
    title_bar: Hsla,
    danger: Hsla,
}

struct ParqForgeApp {
    /// 分区数据集的分区树（单文件时为空）。
    tree: Vec<TreeItem>,
    /// 分区节点总数 / 文件总数。
    node_count: usize,
    file_count: usize,
    /// 已折叠的分区节点（按节点 id）。
    collapsed: HashSet<usize>,
    /// 分区栏是否隐藏（腾出空间给数据表格）。
    sidebar_hidden: bool,
    /// 侧栏宽度（可拖拽调整）。
    sidebar_width: f32,
    /// 侧栏拖拽调宽的临时状态。
    resizing: bool,
    resize_start_x: f32,
    resize_start_w: f32,
    /// 当前选中的 sidebar 文件全局索引。
    current: Option<usize>,
    /// 打开时的路径（数据集为目录、单文件为文件）；用于顶部路径条，始终显示。
    source_path: Option<String>,
    /// 数据集中当前所查看文件相对根的路径（面包屑第二段）；单文件为 None。
    current_file: Option<String>,
    tab: Tab,
    data_table: Entity<TableState<StringTable>>,
    schema_view: Entity<TableState<StringTable>>,
    info: Option<core::SchemaInfo>,
    /// 数据表已展示行数 / 当前文件真实总行数（用于截断提示）。
    data_rows: usize,
    data_total: usize,
    /// 数据列数（不含 "#" 行号列）/ 文件大小 / 上次加载耗时（毫秒）——状态栏用。
    data_cols: usize,
    file_size: u64,
    load_ms: u64,
    /// 是否正在后台加载。
    loading: bool,
    /// 打开/加载失败的错误信息（用于错误面板）。
    error: Option<String>,
    /// 加载代次：每次发起加载自增，异步结果只在代次匹配时应用（避免快速切换的竞态）。
    load_gen: u64,
    /// 标题栏 logo 图像（一次构建、多次复用）。
    logo: Arc<Image>,
    /// 单元格详情框 / 侧栏列表的滚动句柄（供可见滚动条追踪）。
    cell_scroll: ScrollHandle,
    sidebar_scroll: ScrollHandle,
    // 查找（数据页 Ctrl+F 式查找+高亮跳转）。
    find_open: bool,
    search: Entity<InputState>,
    matches: Vec<(usize, usize)>,
    match_idx: usize,
    // 设置。
    show_settings: bool,
    /// 设置面板当前分类。
    settings_tab: SettingsTab,
    /// 设置内容区滚动句柄。
    settings_scroll: ScrollHandle,
    theme_pref: ThemePref,
    /// 界面语言（规范化 locale，如 "zh-CN" / "en"）。
    language: String,
    /// 「关于」页检查更新状态。
    update_status: UpdateStatus,
}

/// 后台加载一个路径的完整结果（全部 Send，可跨线程返回）。
struct OpenOutcome {
    source_path: String,
    tree: Vec<TreeItem>,
    node_count: usize,
    file_count: usize,
    current: Option<usize>,
    info: Option<core::SchemaInfo>,
    schema: StringTable,
    data: StringTable,
    /// 当前展示文件的真实总行数（用于截断提示）。
    data_total: usize,
    /// 当前展示文件的字节大小。
    file_size: u64,
    error: Option<String>,
}

/// 在后台线程执行的重活：打开路径、发现分区、读取首/单文件内容与元信息。
fn load_open(path: String) -> OpenOutcome {
    match core::open(&path) {
        Ok(core::DataSource::File(p)) => {
            let file = p.to_string_lossy().into_owned();
            let fl = load_file(&file);
            let schema = fl
                .info
                .as_ref()
                .map(schema_table)
                .unwrap_or_else(StringTable::empty);
            OpenOutcome {
                source_path: file,
                tree: Vec::new(),
                node_count: 0,
                file_count: 0,
                current: None,
                info: fl.info,
                schema,
                data: fl.data,
                data_total: fl.total_rows,
                file_size: fl.file_size,
                error: fl.error,
            }
        }
        Ok(core::DataSource::Dataset(ds)) => {
            let root = ds.root.to_string_lossy().into_owned();
            let (tree, node_count, file_count) = build_tree(&ds);
            let first = ds
                .files
                .first()
                .map(|f| f.path.to_string_lossy().into_owned());
            // 数据集级 schema（含分区列）+ 汇总行数/文件数。
            let info = core::schema_info(&core::DataSource::Dataset(ds)).ok();
            let schema = info
                .as_ref()
                .map(schema_table)
                .unwrap_or_else(StringTable::empty);
            let (data, data_total, file_size, current, error) = match first {
                Some(f) => {
                    let fl = load_file(&f);
                    (fl.data, fl.total_rows, fl.file_size, Some(0), fl.error)
                }
                None => (StringTable::empty(), 0, 0, None, None),
            };
            OpenOutcome {
                source_path: root,
                tree,
                node_count,
                file_count,
                current,
                info,
                schema,
                data,
                data_total,
                file_size,
                error,
            }
        }
        Err(e) => OpenOutcome {
            source_path: path.clone(),
            tree: Vec::new(),
            node_count: 0,
            file_count: 0,
            current: None,
            info: None,
            schema: StringTable::empty(),
            data: StringTable::empty(),
            data_total: 0,
            file_size: 0,
            error: Some(format!("{path}: {e}")),
        },
    }
}

impl ParqForgeApp {
    fn new(path: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let data_table = cx.new(|cx| TableState::new(StringTable::empty(), window, cx));
        let schema_view = cx.new(|cx| TableState::new(StringTable::empty(), window, cx));
        // 设置：加载持久化偏好。主题默认跟随系统；语言默认中文（已在 main() 应用 locale）。
        let settings = config::Settings::load();
        let theme_pref = ThemePref::from_str(&settings.theme);
        apply_theme(theme_pref, window, cx);
        let language = i18n::normalize_locale(&settings.language).to_string();
        i18n::apply_locale(&language);
        let entity = cx.entity();
        window
            .observe_window_appearance(move |window, cx| {
                entity.update(cx, |this, cx| {
                    if this.theme_pref == ThemePref::System {
                        Theme::sync_system_appearance(Some(window), cx);
                        cx.notify();
                    }
                });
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
        let mut this = Self {
            tree: Vec::new(),
            node_count: 0,
            file_count: 0,
            collapsed: HashSet::new(),
            sidebar_hidden: false,
            sidebar_width: 280.0,
            resizing: false,
            resize_start_x: 0.0,
            resize_start_w: 0.0,
            current: None,
            source_path: None,
            current_file: None,
            tab: Tab::Data,
            data_table,
            schema_view,
            info: None,
            data_rows: 0,
            data_total: 0,
            data_cols: 0,
            file_size: 0,
            load_ms: 0,
            loading: false,
            error: None,
            load_gen: 0,
            logo: Arc::new(Image::from_bytes(ImageFormat::Png, LOGO_PNG.to_vec())),
            cell_scroll: ScrollHandle::new(),
            sidebar_scroll: ScrollHandle::new(),
            find_open: false,
            search,
            matches: Vec::new(),
            match_idx: 0,
            show_settings: false,
            settings_tab: SettingsTab::General,
            settings_scroll: ScrollHandle::new(),
            theme_pref,
            language,
            update_status: UpdateStatus::Idle,
        };
        if let Some(p) = path {
            this.open_source(p, window, cx);
        }
        this
    }

    /// 持久化当前设置（主题 + 语言）。
    fn save_settings(&self) {
        config::Settings {
            theme: self.theme_pref.as_str().to_string(),
            language: self.language.clone(),
        }
        .save();
    }

    /// 切换主题偏好：应用、持久化。
    fn set_theme(&mut self, pref: ThemePref, window: &mut Window, cx: &mut Context<Self>) {
        self.theme_pref = pref;
        apply_theme(pref, window, cx);
        self.save_settings();
        cx.notify();
    }

    /// 切换界面语言：应用全局 locale、刷新查找框占位符、持久化并整窗重绘。
    fn set_language(&mut self, lang: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.language = i18n::normalize_locale(lang).to_string();
        i18n::apply_locale(&self.language);
        // 占位符在 InputState 构造时固化，不随 tr() 重渲染更新——切语言后手动重设。
        let ph = tr("find.placeholder");
        self.search
            .update(cx, |s, cx| s.set_placeholder(ph, window, cx));
        self.save_settings();
        // 整窗刷新，让 gpui-component 内置文案与本应用文案一并按新 locale 重绘。
        window.refresh();
        cx.notify();
    }

    /// 打开一个路径（异步）：显示路径与 loading 态，重活在后台线程执行，完成后回填。
    /// 单文件直接加载；分区目录按分区分组列出文件、Schema 用数据集级（含分区列）元信息、默认加载首文件。
    fn open_source(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let load_id = self.begin_load(cx);
        self.source_path = Some(path.clone());
        self.tree.clear();
        self.node_count = 0;
        self.file_count = 0;
        self.collapsed.clear();
        self.current = None;
        self.current_file = None;
        cx.notify();

        let task = cx.background_executor().spawn(async move {
            let t0 = std::time::Instant::now();
            let out = load_open(path);
            (out, t0.elapsed().as_millis() as u64)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (out, ms) = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.load_gen != load_id {
                    return; // 已被更晚的加载取代
                }
                this.loading = false;
                this.source_path = Some(out.source_path);
                this.tree = out.tree;
                this.node_count = out.node_count;
                this.file_count = out.file_count;
                this.current = out.current;
                this.current_file = this.current.and_then(|i| find_file_rel(&this.tree, i));
                this.info = out.info;
                this.error = out.error;
                this.data_rows = out.data.rows.len();
                this.data_total = out.data_total;
                this.data_cols = out.data.columns.len().saturating_sub(1);
                this.file_size = out.file_size;
                this.load_ms = ms;
                this.schema_view = cx.new(|cx| TableState::new(out.schema, window, cx));
                this.data_table = cx.new(|cx| {
                    TableState::new(out.data, window, cx)
                        .cell_selectable(true)
                        .row_header(false)
                });
                this.matches.clear();
                this.match_idx = 0;
                if this.find_open {
                    this.recompute_matches(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 分区数据集中切换文件（异步）：只重载数据表，路径条/Schema/元信息保持数据集级不变。
    fn select_file(
        &mut self,
        index: usize,
        path: String,
        rel: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.current == Some(index) {
            return;
        }
        self.current = Some(index);
        self.current_file = Some(rel);
        let load_id = self.begin_load(cx);
        cx.notify();

        let task = cx.background_executor().spawn(async move {
            let t0 = std::time::Instant::now();
            let fl = load_file(&path);
            (fl, t0.elapsed().as_millis() as u64)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (fl, ms) = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.load_gen != load_id {
                    return;
                }
                this.loading = false;
                this.error = fl.error;
                this.data_rows = fl.data.rows.len();
                this.data_total = fl.total_rows;
                this.data_cols = fl.data.columns.len().saturating_sub(1);
                this.file_size = fl.file_size;
                this.load_ms = ms;
                this.data_table = cx.new(|cx| {
                    TableState::new(fl.data, window, cx)
                        .cell_selectable(true)
                        .row_header(false)
                });
                this.matches.clear();
                this.match_idx = 0;
                if this.find_open {
                    this.recompute_matches(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 显示 / 隐藏分区栏。
    fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_hidden = !self.sidebar_hidden;
        cx.notify();
    }

    /// 是否所有分区节点都已折叠。
    fn all_collapsed(&self) -> bool {
        self.node_count > 0 && self.collapsed.len() == self.node_count
    }

    /// 全部折叠 / 全部展开（在两态间切换）。
    fn toggle_all_collapsed(&mut self, cx: &mut Context<Self>) {
        if self.all_collapsed() {
            self.collapsed.clear();
        } else {
            self.collapsed = (0..self.node_count).collect();
        }
        cx.notify();
    }

    /// 发起一次加载：自增代次、进入 loading、清除旧错误。返回本次代次。
    fn begin_load(&mut self, _cx: &mut Context<Self>) -> u64 {
        self.load_gen += 1;
        self.loading = true;
        self.error = None;
        self.load_gen
    }

    // ---------- 查找（数据页）----------

    /// 打开/关闭查找条；打开时聚焦输入框，关闭时清除高亮与匹配。
    fn toggle_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_open = !self.find_open;
        if self.find_open {
            self.tab = Tab::Data;
            self.search.update(cx, |s, cx| s.focus(window, cx));
            self.recompute_matches(cx);
        } else {
            self.matches.clear();
            self.data_table.update(cx, |t, cx| {
                t.delegate_mut().query = None;
                cx.notify();
            });
        }
        cx.notify();
    }

    /// 按当前关键词重算命中单元格，设置高亮并跳转到首个命中。
    fn recompute_matches(&mut self, cx: &mut Context<Self>) {
        let ql = self.search.read(cx).value().trim().to_lowercase();
        // 更新委托里的高亮关键词。
        let query = (!ql.is_empty()).then(|| ql.clone());
        self.data_table.update(cx, |t, cx| {
            t.delegate_mut().query = query;
            cx.notify();
        });
        // 扫描已加载行计算命中。
        self.matches = if ql.is_empty() {
            Vec::new()
        } else {
            let table = self.data_table.read(cx);
            let d = table.delegate();
            let mut m = Vec::new();
            for (r, row) in d.rows.iter().enumerate() {
                for (c, cell) in row.iter().enumerate() {
                    if cell.to_lowercase().contains(&ql) {
                        m.push((r, c));
                    }
                }
            }
            m
        };
        self.match_idx = 0;
        if !self.matches.is_empty() {
            self.jump_to_match(cx);
        }
        cx.notify();
    }

    /// 选中并滚动到当前命中的单元格。
    fn jump_to_match(&mut self, cx: &mut Context<Self>) {
        if let Some(&(r, c)) = self.matches.get(self.match_idx) {
            self.data_table.update(cx, |t, cx| {
                t.set_selected_cell(r, c, cx);
                t.scroll_to_row(r, cx);
                t.scroll_to_col(c, cx);
            });
        }
    }

    fn find_step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let n = self.matches.len();
        if n == 0 {
            return;
        }
        self.match_idx = if forward {
            (self.match_idx + 1) % n
        } else {
            (self.match_idx + n - 1) % n
        };
        self.jump_to_match(cx);
        cx.notify();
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
                let _ = this.update_in(cx, |this, window, cx| {
                    this.open_source(path.to_string_lossy().into_owned(), window, cx);
                });
            }
        })
        .detach();
    }

    fn toggle_settings(&mut self, cx: &mut Context<Self>) {
        self.show_settings = !self.show_settings;
        cx.notify();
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

// ---------- 渲染 ----------

impl Render for ParqForgeApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme();
        let pal = Palette {
            bg: t.background,
            fg: t.foreground,
            muted: t.muted,
            muted_fg: t.muted_foreground,
            border: t.border,
            popover: t.popover,
            accent: t.accent,
            link: t.link,
            title_bar: t.title_bar,
            danger: t.danger,
        };
        let opened = self.source_path.is_some();

        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(pal.bg)
            .text_color(pal.fg)
            // 侧栏拖拽调宽：拖动中在根节点跟踪鼠标移动/松开。
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _w, cx| {
                if this.resizing {
                    let x = f32::from(ev.position.x);
                    this.sidebar_width =
                        (this.resize_start_w + (x - this.resize_start_x)).clamp(180.0, 560.0);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _w, cx| {
                    if this.resizing {
                        this.resizing = false;
                        cx.notify();
                    }
                }),
            )
            // 快捷键动作处理：Ctrl+F 开关查找；Esc 关闭查找。
            .on_action(cx.listener(|this, _: &ToggleFind, window, cx| this.toggle_find(window, cx)))
            .on_action(cx.listener(|this, _: &CloseFind, window, cx| {
                if this.find_open {
                    this.toggle_find(window, cx);
                }
            }))
            .drag_over::<ExternalPaths>(move |style, _paths, _window, _cx| style.bg(pal.accent))
            .on_drop::<ExternalPaths>(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                if let Some(path) = paths.paths().first() {
                    this.open_source(path.to_string_lossy().into_owned(), window, cx);
                }
            }))
            .child(self.render_titlebar(window, pal, cx))
            .when(opened, |root| root.child(self.render_pathbar(pal)))
            .child(self.render_body(pal, cx))
            // 状态栏常驻（加载中也保留，避免切换文件时布局跳动）；仅错误态隐藏。
            .when(opened && self.error.is_none(), |root| {
                root.child(self.render_statusbar(pal))
            })
            .when(self.show_settings, |root| {
                root.child(self.render_settings(pal, window, cx))
            })
    }
}

impl ParqForgeApp {
    /// 自绘标题栏：拖拽区 + 设置齿轮 + 最小化/最大化/关闭。
    fn render_titlebar(
        &self,
        window: &Window,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let max_icon = if window.is_maximized() {
            IconName::WindowRestore
        } else {
            IconName::WindowMaximize
        };
        // 标题栏图标统一色：前景色降透明得到深灰（非纯黑），左右两侧图标一致。
        let tint = pal.fg.opacity(0.7);

        h_flex()
            .relative()
            .h(px(34.))
            .w_full()
            .flex_shrink_0()
            .items_center()
            .bg(pal.title_bar)
            .border_b_1()
            .border_color(pal.border)
            // 左区：logo（可拖拽）+ 打开文件/目录。
            .child(
                div()
                    .h_full()
                    .flex()
                    .items_center()
                    .px_2()
                    .window_control_area(WindowControlArea::Drag)
                    .child(img(self.logo.clone()).size(px(18.))),
            )
            .child(
                Button::new("open-file")
                    .ghost()
                    .icon(Icon::new(IconName::File).text_color(tint))
                    .tooltip(tr("titlebar.open_file"))
                    .with_size(Size::Small)
                    .on_click(
                        cx.listener(|this, _, window, cx| {
                            this.open_dialog(true, false, window, cx)
                        }),
                    ),
            )
            .child(
                Button::new("open-dir")
                    .ghost()
                    .icon(Icon::new(IconName::Folder).text_color(tint))
                    .tooltip(tr("titlebar.open_dir"))
                    .with_size(Size::Small)
                    .on_click(
                        cx.listener(|this, _, window, cx| {
                            this.open_dialog(false, true, window, cx)
                        }),
                    ),
            )
            // 分区栏显示/隐藏（仅数据集时出现）。
            .when(!self.tree.is_empty(), |bar| {
                bar.child(
                    Button::new("toggle-sidebar")
                        .ghost()
                        .icon(
                            Icon::new(if self.sidebar_hidden {
                                IconName::PanelLeftOpen
                            } else {
                                IconName::PanelLeftClose
                            })
                            .text_color(tint),
                        )
                        .tooltip(if self.sidebar_hidden {
                            tr("titlebar.show_sidebar")
                        } else {
                            tr("titlebar.hide_sidebar")
                        })
                        .with_size(Size::Small)
                        .on_click(cx.listener(|this, _, _w, cx| this.toggle_sidebar(cx))),
                )
            })
            // 中区：可拖拽空白，把右区推到边缘。
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            // 右区：设置 + 窗口控制。
            .child(
                Button::new("settings")
                    .ghost()
                    // 齿轮图形更密，视觉偏黑，单独调浅一档与其它图标观感一致。
                    .icon(Icon::new(IconName::Settings).text_color(pal.fg.opacity(0.6)))
                    .tooltip(tr("titlebar.settings"))
                    .with_size(Size::Small)
                    .on_click(cx.listener(|this, _, _window, cx| this.toggle_settings(cx))),
            )
            .child(self.win_button(
                "win-min",
                WindowControlArea::Min,
                IconName::WindowMinimize,
                false,
                pal,
            ))
            .child(self.win_button("win-max", WindowControlArea::Max, max_icon, false, pal))
            .child(self.win_button(
                "win-close",
                WindowControlArea::Close,
                IconName::WindowClose,
                true,
                pal,
            ))
            // 居中应用名：绝对定位覆盖层，纯展示（无 id/监听/控制区）——不挡按钮点击，
            // 也不挡下层拖拽空白的窗口拖动/双击最大化。
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_xs()
                            .text_color(pal.muted_fg.opacity(0.7))
                            .child("ParqForge"),
                    ),
            )
    }

    fn win_button(
        &self,
        id: &'static str,
        area: WindowControlArea,
        icon: IconName,
        is_close: bool,
        pal: Palette,
    ) -> impl IntoElement {
        let (hover_bg, hover_fg) = if is_close {
            (pal.danger, rgb(0xffffff).into())
        } else {
            // 前景色低透明叠加，比 muted 更明显的悬停底色（随主题自适应）。
            (pal.fg.opacity(0.14), pal.fg)
        };
        div()
            .id(id)
            .w(px(44.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(pal.fg.opacity(0.7))
            .window_control_area(area)
            .hover(move |s| s.bg(hover_bg).text_color(hover_fg))
            .child(Icon::new(icon).size(px(14.)))
    }

    /// 内容区顶部路径条（面包屑）：目录（弱化）› 当前文件（加亮）；数据集固定显示打开的目录，
    /// 长路径自动换行。单文件时无第二段。
    fn render_pathbar(&self, pal: Palette) -> impl IntoElement {
        let root = self
            .source_path
            .clone()
            .unwrap_or_else(|| tr("pathbar.no_file"));
        div()
            .w_full()
            .flex_shrink_0()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(pal.border)
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5()
                    .text_sm()
                    // 目录段（弱化）。
                    .child(
                        div()
                            .text_color(pal.muted_fg)
                            .child(SharedString::from(root)),
                    )
                    // 当前文件段（加亮），仅数据集有。
                    .when_some(self.current_file.clone(), |this, file| {
                        this.child(div().text_color(pal.muted_fg.opacity(0.7)).child("›"))
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal.fg)
                                    .child(SharedString::from(file)),
                            )
                    }),
            )
    }

    /// 右侧竖排 Tab 图标条（贴右边框），图标带悬停 tooltip。
    fn render_tab_strip(&self, pal: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .w(px(44.))
            .h_full()
            .flex_shrink_0()
            .items_center()
            .gap_1()
            .py_2()
            .border_l_1()
            .border_color(pal.border)
            .child(self.tab_icon(
                "t-data",
                IconName::LayoutDashboard,
                tr("tab.data"),
                Tab::Data,
                cx,
            ))
            .child(self.tab_icon(
                "t-schema",
                IconName::Menu,
                tr("tab.schema"),
                Tab::Schema,
                cx,
            ))
            // 分隔 + 查找（作用于数据页）。
            .child(div().my_1().w(px(20.)).h(px(1.)).bg(pal.border))
            .child(
                Button::new("find")
                    .ghost()
                    .icon(IconName::Search)
                    .tooltip(tr("find.tooltip"))
                    .with_size(Size::Small)
                    .selected(self.find_open)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_find(window, cx))),
            )
    }

    fn tab_icon(
        &self,
        id: &'static str,
        icon: IconName,
        tip: String,
        which: Tab,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        Button::new(id)
            .ghost()
            .icon(icon)
            .tooltip(tip)
            .with_size(Size::Small)
            .selected(self.tab == which)
            .on_click(cx.listener(move |this, _, _window, cx| {
                this.tab = which;
                cx.notify();
            }))
    }

    fn render_body(&self, pal: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        // 用「拉伸」的 flex 行（而非 h_flex，其为 items_center，会让子元素拿不到完整高度、
        // 导致表格 size_full 塌成 0）。
        let opened = self.source_path.is_some();
        div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .when(!self.tree.is_empty() && !self.sidebar_hidden, |b| {
                b.child(self.render_sidebar(pal, cx))
                    // 拖拽调宽手柄。
                    .child(
                        div()
                            .id("sidebar-resize")
                            .w(px(5.))
                            .h_full()
                            .flex_shrink_0()
                            .cursor(CursorStyle::ResizeLeftRight)
                            .hover(|s| s.bg(pal.border))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, _w, cx| {
                                    this.resizing = true;
                                    this.resize_start_x = f32::from(ev.position.x);
                                    this.resize_start_w = this.sidebar_width;
                                    cx.notify();
                                }),
                            ),
                    )
            })
            .child(self.render_content(pal, cx))
            .when(opened, |b| b.child(self.render_tab_strip(pal, cx)))
    }

    /// 递归渲染分区树：分区节点（可折叠）+ 叶子文件，按层缩进。
    fn render_tree(
        &self,
        items: &[TreeItem],
        depth: usize,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let base = 6.0 + depth as f32 * 14.0;
        for item in items {
            match item {
                TreeItem::Node(n) => {
                    let collapsed = self.collapsed.contains(&n.id);
                    let nid = n.id;
                    out.push(
                        h_flex()
                            .id(("node", n.id))
                            .items_center()
                            .gap_1()
                            .pl(px(base))
                            .pr_1()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.fg)
                            .hover(|s| s.bg(pal.muted))
                            .child(
                                div().text_color(pal.muted_fg).child(
                                    Icon::new(if collapsed {
                                        IconName::ChevronRight
                                    } else {
                                        IconName::ChevronDown
                                    })
                                    .size(px(12.)),
                                ),
                            )
                            .child(SharedString::from(format!("{}  ({})", n.label, n.count)))
                            .on_click(cx.listener(move |this, _, _w, cx| {
                                if !this.collapsed.remove(&nid) {
                                    this.collapsed.insert(nid);
                                }
                                cx.notify();
                            }))
                            .into_any_element(),
                    );
                    if !collapsed {
                        out.extend(self.render_tree(&n.children, depth + 1, pal, cx));
                    }
                }
                TreeItem::File(f) => {
                    let selected = self.current == Some(f.index);
                    let path = f.path.clone();
                    let rel = f.rel.clone();
                    let idx = f.index;
                    out.push(
                        div()
                            .id(("file", f.index))
                            .pl(px(base + 16.0))
                            .pr_2()
                            .py_1()
                            .rounded_md()
                            .text_sm()
                            .cursor_pointer()
                            .when(selected, |s| s.bg(pal.muted).text_color(pal.fg))
                            .when(!selected, |s| s.text_color(pal.muted_fg))
                            .hover(|s| s.bg(pal.muted))
                            .child(SharedString::from(f.label.clone()))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.select_file(idx, path.clone(), rel.clone(), window, cx)
                            }))
                            .into_any_element(),
                    );
                }
            }
        }
        out
    }

    /// 左侧分区树：顶部显示文件总数与全部折叠/展开；下方为可折叠的分区树。
    fn render_sidebar(&self, pal: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .w(px(self.sidebar_width))
            .h_full()
            .flex_shrink_0()
            .border_r_1()
            .border_color(pal.border)
            .child(
                h_flex()
                    .items_center()
                    .pl_3()
                    .pr_1()
                    .py_1()
                    .flex_shrink_0()
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.muted_fg)
                            .child(SharedString::from(
                                rust_i18n::t!("sidebar.files", n => self.file_count).to_string(),
                            )),
                    )
                    .child(
                        Button::new("collapse-all")
                            .ghost()
                            .icon(IconName::ChevronsUpDown)
                            .tooltip(if self.all_collapsed() {
                                tr("sidebar.expand_all")
                            } else {
                                tr("sidebar.collapse_all")
                            })
                            .with_size(Size::XSmall)
                            .on_click(cx.listener(|this, _, _w, cx| this.toggle_all_collapsed(cx))),
                    ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        v_flex()
                            .id("sidebar-list")
                            .size_full()
                            .px_1()
                            .py_1()
                            .gap_0p5()
                            .overflow_y_scroll()
                            .track_scroll(&self.sidebar_scroll)
                            .children(self.render_tree(&self.tree, 0, pal, cx)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .right_0()
                            .bottom_0()
                            .w(px(12.))
                            .child(Scrollbar::vertical(&self.sidebar_scroll)),
                    ),
            )
    }

    fn render_content(&self, pal: Palette, cx: &mut Context<Self>) -> AnyElement {
        if self.loading {
            return v_flex()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .gap_3()
                .child(Spinner::new().with_size(Size::Medium))
                .child(
                    div()
                        .text_sm()
                        .text_color(pal.muted_fg)
                        .child(tr("content.loading")),
                )
                .into_any_element();
        }

        if let Some(err) = &self.error {
            return self.render_error(err, pal).into_any_element();
        }

        if self.source_path.is_none() {
            return div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .justify_center()
                .px_4()
                .child(
                    // 占满可用宽度并居中；文字自然成段，仅在靠近边框放不下时换行（不硬分隔）。
                    div()
                        .w_full()
                        .text_center()
                        .text_color(pal.muted_fg)
                        .child(SharedString::from(tr("content.empty"))),
                )
                .into_any_element();
        }

        match self.tab {
            // 表格（受限 flex 容器直接子元素，保证滚动条正常）+ 底部状态/单元格详情条。
            Tab::Data => v_flex()
                .flex_1()
                .h_full()
                .min_w_0()
                .min_h_0()
                .when(self.find_open, |this| {
                    this.child(self.render_find_bar(pal, cx))
                })
                .child(
                    div().flex_1().min_w_0().min_h_0().p_2().child(
                        DataTable::new(&self.data_table)
                            .with_size(Size::Small)
                            .stripe(true)
                            .bordered(true)
                            .scrollbar_visible(true, true),
                    ),
                )
                .child(self.render_data_footer(pal, cx))
                .into_any_element(),
            // Schema：顶部单行元信息摘要，其余空间全部给 Schema 表格（DataTable，与数据表一致）。
            Tab::Schema => v_flex()
                .flex_1()
                .h_full()
                .min_w_0()
                .min_h_0()
                .child(self.render_info_line(pal))
                .child(
                    div().flex_1().min_w_0().min_h_0().p_2().child(
                        DataTable::new(&self.schema_view)
                            .with_size(Size::Small)
                            .stripe(true)
                            .bordered(true)
                            .scrollbar_visible(true, true),
                    ),
                )
                .into_any_element(),
        }
    }

    /// 数据页查找条：输入框 + 命中计数 + 上/下一个 + 关闭。
    fn render_find_bar(&self, pal: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let count = {
            let q = self.search.read(cx).value();
            if q.trim().is_empty() {
                String::new()
            } else if self.matches.is_empty() {
                tr("find.no_match")
            } else {
                format!("{} / {}", self.match_idx + 1, self.matches.len())
            }
        };
        let has = !self.matches.is_empty();

        h_flex()
            .flex_shrink_0()
            .items_center()
            .gap_2()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(pal.border)
            .child(
                div()
                    .text_color(pal.muted_fg)
                    .child(Icon::new(IconName::Search).size(px(14.))),
            )
            .child(
                div()
                    .w(px(240.))
                    .child(Input::new(&self.search).appearance(true)),
            )
            .child(
                div()
                    .w(px(72.))
                    .text_xs()
                    .text_color(pal.muted_fg)
                    .child(SharedString::from(count)),
            )
            .child(
                Button::new("find-prev")
                    .ghost()
                    .icon(IconName::ChevronUp)
                    .tooltip(tr("find.prev"))
                    .with_size(Size::XSmall)
                    .disabled(!has)
                    .on_click(cx.listener(|this, _, _w, cx| this.find_step(false, cx))),
            )
            .child(
                Button::new("find-next")
                    .ghost()
                    .icon(IconName::ChevronDown)
                    .tooltip(tr("find.next"))
                    .with_size(Size::XSmall)
                    .disabled(!has)
                    .on_click(cx.listener(|this, _, _w, cx| this.find_step(true, cx))),
            )
            .child(div().flex_1())
            .child(
                Button::new("find-close")
                    .ghost()
                    .icon(IconName::Close)
                    .tooltip(tr("find.close"))
                    .with_size(Size::XSmall)
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_find(window, cx))),
            )
    }

    /// 数据表底部条：选中单元格时显示其完整值 + 复制/关闭（#9）。行/列统计已移到底部状态栏。
    fn render_data_footer(&self, pal: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        // 取出选中单元格的列名与完整值（clone），释放对 cx 的借用。
        let detail = {
            let table = self.data_table.read(cx);
            let d = table.delegate();
            table.selected_cell().and_then(|(r, c)| {
                Some((d.columns.get(c)?.clone(), d.rows.get(r)?.get(c)?.clone()))
            })
        };

        let mut footer = v_flex().flex_shrink_0();
        if let Some((col, val)) = detail {
            let copy = val.clone();
            footer = footer.child(
                h_flex()
                    .items_start()
                    .gap_2()
                    .px_3()
                    .py_1p5()
                    // 限制详情条整体高度，避免超长值撑满画面、挡住表格无法操作。
                    .max_h(px(160.))
                    .border_t_1()
                    .border_color(pal.border)
                    .bg(pal.muted.opacity(0.4))
                    .child(
                        div()
                            .flex_shrink_0()
                            .pt_0p5()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.muted_fg)
                            .child(SharedString::from(col)),
                    )
                    // 值区：限高 + 纵向滚动 + 可见滚动条，内容太长时在框内滚动查看。
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .id("cell-detail-scroll")
                                    .max_h(px(140.))
                                    .overflow_y_scroll()
                                    .track_scroll(&self.cell_scroll)
                                    .text_sm()
                                    .text_color(pal.fg)
                                    .child(SharedString::from(val)),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .right_0()
                                    .bottom_0()
                                    .w(px(12.))
                                    .child(
                                        Scrollbar::vertical(&self.cell_scroll)
                                            .scrollbar_show(ScrollbarShow::Always),
                                    ),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap_1()
                            .child(
                                Button::new("copy-cell")
                                    .ghost()
                                    .icon(IconName::Copy)
                                    .tooltip(tr("cell.copy"))
                                    .with_size(Size::XSmall)
                                    .on_click(cx.listener(move |_, _, _window, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy.clone(),
                                        ));
                                    })),
                            )
                            .child(
                                Button::new("close-cell")
                                    .ghost()
                                    .icon(IconName::Close)
                                    .tooltip(tr("cell.close"))
                                    .with_size(Size::XSmall)
                                    .on_click(cx.listener(|this, _, _window, cx| {
                                        this.data_table.update(cx, |t, cx| t.clear_selection(cx));
                                    })),
                            ),
                    ),
            );
        }

        footer
    }

    /// 底部状态栏（跨 Tab 常驻）：行数（含截断）· 列数 · 文件大小 · 加载耗时。
    fn render_statusbar(&self, pal: Palette) -> impl IntoElement {
        let rows = if self.data_total > self.data_rows {
            rust_i18n::t!(
                "status.rows_truncated",
                shown => group_int(self.data_rows),
                total => group_int(self.data_total)
            )
            .to_string()
        } else {
            rust_i18n::t!("status.rows", n => group_int(self.data_rows)).to_string()
        };
        let item = |s: String| div().child(SharedString::from(s));
        let sep = || div().text_color(pal.muted_fg.opacity(0.45)).child("·");

        h_flex()
            .w_full()
            .flex_shrink_0()
            .items_center()
            .gap_3()
            .px_3()
            .py_1()
            .border_t_1()
            .border_color(pal.border)
            .text_xs()
            .text_color(pal.muted_fg)
            .child(item(rows))
            .child(sep())
            .child(item(
                rust_i18n::t!("status.columns", n => self.data_cols).to_string(),
            ))
            .child(sep())
            .child(item(human_size(self.file_size)))
            .child(sep())
            .child(item(
                rust_i18n::t!("status.read_ms", ms => self.load_ms).to_string(),
            ))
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
                    .child(SharedString::from(msg.to_string())),
            )
    }

    /// 顶部单行文件元信息摘要。
    fn render_info_line(&self, pal: Palette) -> impl IntoElement {
        let text = match &self.info {
            Some(i) => format!(
                "rows: {}    columns: {}    row groups: {}    files: {}    partitions: [{}]",
                i.num_rows,
                i.columns.len(),
                i.num_row_groups,
                i.num_files,
                i.partition_cols.join(", ")
            ),
            None => "无法读取该文件的元信息。".to_string(),
        };
        div()
            .flex_shrink_0()
            .w_full()
            .px_3()
            .py_2()
            .text_sm()
            .font_family("monospace")
            .text_color(pal.muted_fg)
            .border_b_1()
            .border_color(pal.border)
            .overflow_hidden()
            .text_ellipsis()
            .child(SharedString::from(text))
    }

    /// 一个「分段选项」按钮（主题 / 语言共用）：选中态高亮。
    fn seg_option(
        &self,
        id: impl Into<gpui::ElementId>,
        active: bool,
        label: impl Into<SharedString>,
        pal: Palette,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl IntoElement {
        div()
            .id(id)
            .px_3()
            .py_1p5()
            .rounded_md()
            .border_1()
            .border_color(if active { pal.accent } else { pal.border })
            .when(active, |s| s.bg(pal.muted).text_color(pal.fg))
            .when(!active, |s| s.text_color(pal.muted_fg))
            .cursor_pointer()
            .hover(|s| s.bg(pal.muted))
            .child(label.into())
            .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx)))
    }

    /// 主题选项按钮。
    fn theme_option(
        &self,
        pref: ThemePref,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        self.seg_option(
            SharedString::from(format!("theme-{}", pref.as_str())),
            self.theme_pref == pref,
            tr(pref.label_key()),
            pal,
            cx,
            move |this, window, cx| this.set_theme(pref, window, cx),
        )
    }

    /// 语言选项按钮（语言名用本地写法，不翻译）。
    fn lang_option(
        &self,
        code: &'static str,
        label: &'static str,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        self.seg_option(
            SharedString::from(format!("lang-{code}")),
            self.language == code,
            label,
            pal,
            cx,
            move |this, window, cx| this.set_language(code, window, cx),
        )
    }

    /// 设置内的一个「小节」：小标题在上、控件在下。
    fn settings_group(
        &self,
        label: String,
        control: impl IntoElement,
        pal: Palette,
    ) -> impl IntoElement {
        v_flex()
            .gap_1p5()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal.fg)
                    .child(label),
            )
            .child(control)
    }

    /// 「关于」区一行：标签（弱化）+ 值。
    fn about_row(&self, label: String, value: String, pal: Palette) -> impl IntoElement {
        h_flex()
            .w_full()
            .justify_between()
            .items_center()
            .py_0p5()
            .text_sm()
            .child(div().text_color(pal.muted_fg).child(label))
            .child(div().text_color(pal.fg).child(value))
    }

    /// 设置面板左侧分类导航（竖排）。新增分类只需扩展 SettingsTab::ALL。
    fn render_settings_rail(&self, pal: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rail = v_flex()
            .w(px(124.))
            .flex_shrink_0()
            .h_full()
            .gap_0p5()
            .px_2()
            .py_2()
            .border_r_1()
            .border_color(pal.border);
        for (tab, key) in SettingsTab::ALL {
            let active = self.settings_tab == tab;
            let mut item = div()
                .id(SharedString::from(format!("settings-tab-{key}")))
                .w_full()
                .px_3()
                .py_1()
                .rounded_md()
                .text_sm()
                .cursor_pointer()
                .child(tr(key))
                .on_click(cx.listener(move |this, _, _w, cx| {
                    this.settings_tab = tab;
                    cx.notify();
                }));
            if active {
                item = item
                    .bg(pal.muted)
                    .text_color(pal.fg)
                    .font_weight(FontWeight::MEDIUM);
            } else {
                item = item.text_color(pal.muted_fg).hover(|s| s.bg(pal.muted));
            }
            rail = rail.child(item);
        }
        rail
    }

    /// 当前分类的内容区。
    fn render_settings_content(&self, pal: Palette, cx: &mut Context<Self>) -> AnyElement {
        match self.settings_tab {
            SettingsTab::General => v_flex()
                .gap_4()
                .px_4()
                .py_3()
                .child(
                    self.settings_group(
                        tr("settings.theme"),
                        h_flex()
                            .gap_2()
                            .child(self.theme_option(ThemePref::System, pal, cx))
                            .child(self.theme_option(ThemePref::Light, pal, cx))
                            .child(self.theme_option(ThemePref::Dark, pal, cx)),
                        pal,
                    ),
                )
                .child(
                    self.settings_group(
                        tr("settings.language"),
                        h_flex()
                            .gap_2()
                            .child(self.lang_option("zh-CN", "中文", pal, cx))
                            .child(self.lang_option("en", "English", pal, cx)),
                        pal,
                    ),
                )
                .into_any_element(),
            SettingsTab::About => v_flex()
                .gap_1()
                .px_4()
                .py_3()
                .child(self.about_row(
                    tr("about.version"),
                    format!("v{}", env!("CARGO_PKG_VERSION")),
                    pal,
                ))
                .child(
                    h_flex()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .py_0p5()
                        .text_sm()
                        .child(div().text_color(pal.muted_fg).child(tr("about.repo")))
                        .child(
                            div()
                                .id("about-repo-link")
                                .cursor_pointer()
                                .text_color(pal.link)
                                .hover(|s| s.underline())
                                .child(REPO_URL)
                                .on_click(cx.listener(|_, _, _w, cx| cx.open_url(REPO_URL))),
                        ),
                )
                .child(div().my_2().h(px(1.)).w_full().bg(pal.border))
                .child(self.render_update_section(pal, cx))
                .into_any_element(),
        }
    }

    /// 「关于」页检查更新区：检查按钮 + 状态；以及始终可见的「下载页」兜底链接（网络不可达用户）。
    fn render_update_section(&self, pal: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        // 检查结果状态文案 / 链接。
        let status: AnyElement = match &self.update_status {
            UpdateStatus::Idle => div().into_any_element(),
            UpdateStatus::Checking => div()
                .text_sm()
                .text_color(pal.muted_fg)
                .child(tr("about.update.checking"))
                .into_any_element(),
            UpdateStatus::UpToDate => div()
                .text_sm()
                .text_color(pal.muted_fg)
                .child(tr("about.update.uptodate"))
                .into_any_element(),
            UpdateStatus::Failed => div()
                .text_sm()
                .text_color(pal.danger)
                .child(tr("about.update.failed"))
                .into_any_element(),
            UpdateStatus::Available { version, url } => {
                let url = url.clone();
                h_flex()
                    .items_center()
                    .gap_2()
                    .text_sm()
                    .child(
                        div()
                            .text_color(pal.fg)
                            .child(format!("{} v{version}", tr("about.update.available"))),
                    )
                    .child(
                        div()
                            .id("update-goto")
                            .cursor_pointer()
                            .text_color(pal.link)
                            .hover(|s| s.underline())
                            .child(tr("about.update.goto"))
                            .on_click(cx.listener(move |_, _, _w, cx| cx.open_url(&url))),
                    )
                    .into_any_element()
            }
        };

        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .child(
                        Button::new("check-update")
                            .outline()
                            .with_size(Size::Small)
                            .label(tr("about.update.check"))
                            .disabled(matches!(self.update_status, UpdateStatus::Checking))
                            .on_click(cx.listener(|this, _, _w, cx| this.check_update(cx))),
                    )
                    .child(status),
            )
            // 网络不可达兜底：始终提供直达下载页的链接。
            .child(
                h_flex()
                    .items_center()
                    .gap_1()
                    .text_xs()
                    .text_color(pal.muted_fg)
                    .child(tr("about.update.offline_hint"))
                    .child(
                        div()
                            .id("update-releases")
                            .cursor_pointer()
                            .text_color(pal.link)
                            .hover(|s| s.underline())
                            .child(tr("about.update.releases"))
                            .on_click(
                                cx.listener(|_, _, _w, cx| cx.open_url(update::RELEASES_PAGE)),
                            ),
                    ),
            )
    }

    /// 设置面板：全屏遮罩 + 居中面板（标题栏 + 左分类导航 + 右可滚动内容）。
    fn render_settings(
        &self,
        pal: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        // 面板尺寸跟随主窗口，留边距并设上下限；内容超出由右侧内部滚动条承接。
        let viewport = window.viewport_size();
        let panel_w = (f32::from(viewport.width) - 80.0).clamp(460.0, 720.0);
        let panel_h = (f32::from(viewport.height) - 60.0).clamp(320.0, 520.0);

        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000099))
            .id("settings-backdrop")
            .on_click(cx.listener(|this, _, _window, cx| {
                this.show_settings = false;
                cx.notify();
            }))
            .child(
                v_flex()
                    .id("settings-panel")
                    .w(px(panel_w))
                    .h(px(panel_h))
                    .bg(pal.popover)
                    .border_1()
                    .border_color(pal.border)
                    .rounded_lg()
                    .overflow_hidden()
                    .occlude()
                    // 标题栏：标题 + 关闭。
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .justify_between()
                            .items_center()
                            .w_full()
                            .px_4()
                            .py_2()
                            .border_b_1()
                            .border_color(pal.border)
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(tr("settings.title")),
                            )
                            .child(
                                div()
                                    .id("settings-close")
                                    .size(px(26.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .text_color(pal.muted_fg)
                                    .hover(|s| s.bg(pal.muted).text_color(pal.fg))
                                    .on_click(cx.listener(|this, _, _window, cx| {
                                        this.show_settings = false;
                                        cx.notify();
                                    }))
                                    .child(Icon::new(IconName::Close).size(px(14.))),
                            ),
                    )
                    // 主体：左分类导航 + 右内容（带可见滚动条）。
                    .child(
                        h_flex()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .child(self.render_settings_rail(pal, cx))
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .min_h_0()
                                    .child(
                                        div()
                                            .id("settings-content-scroll")
                                            .size_full()
                                            .overflow_y_scroll()
                                            .track_scroll(&self.settings_scroll)
                                            .child(self.render_settings_content(pal, cx)),
                                    )
                                    .child(
                                        div()
                                            .absolute()
                                            .top_0()
                                            .right_0()
                                            .bottom_0()
                                            .w(px(12.))
                                            .child(Scrollbar::vertical(&self.settings_scroll)),
                                    ),
                            ),
                    ),
            )
    }
}

fn main() {
    // 命令行第一个参数作为要打开的路径；无参数以空状态启动。
    let path = std::env::args().nth(1);

    let app = gpui_platform::application().with_assets(gpui_component_assets::Assets);
    app.run(move |cx| {
        gpui_component::init(cx);
        // 悬停显示滚动条：鼠标移到表格区即出现横/纵滚动条，便于发现与滚动；
        // 不像 Always 那样常驻遮挡内容，也不像默认 Scrolling 那样很快淡出看不见。
        Theme::global_mut(cx).scrollbar_show = ScrollbarShow::Hover;

        // 快捷键：Ctrl+F 开关查找（全局）；Esc 关闭查找——用 "Input" 上下文覆盖输入框自带的 Esc。
        cx.bind_keys([
            KeyBinding::new("ctrl-f", ToggleFind, None),
            KeyBinding::new("escape", CloseFind, Some("Input")),
        ]);

        let bounds = Bounds::centered(None, size(px(1100.), px(720.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitleBar::title_bar_options()),
                window_min_size: Some(size(px(640.), px(420.))),
                ..Default::default()
            },
            |window, cx| {
                let view = cx.new(|cx| ParqForgeApp::new(path.clone(), window, cx));
                cx.new(|cx| Root::new(view, window, cx))
            },
        )
        .expect("failed to open main window");

        cx.activate(true);
    });
}
