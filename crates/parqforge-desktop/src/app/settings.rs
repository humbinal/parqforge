//! Appearance, language and release information views.
use super::{
    Accent, ParqForgeApp, SettingsTab, ThemePref, UiDensity, UpdateStatus, appearance::Palette, tr,
    update,
};
use gpui_kit::component::{
    Disableable, IconName, Selectable, Sizable, Size, WindowExt,
    button::Button,
    dialog::Dialog,
    h_flex,
    sidebar::{Sidebar, SidebarMenu, SidebarMenuItem},
    v_flex,
};
use gpui_kit::{AnyElement, Context, FontWeight, SharedString, Window, div, prelude::*, px};
/// 项目主页（设置「关于」页展示与跳转）。
const REPO_URL: &str = "https://github.com/humbinal/parqforge";
impl ParqForgeApp {
    /// 一个「分段选项」按钮（主题 / 语言 / 密度共用）。
    fn seg_option(
        &self,
        id: impl Into<gpui_kit::ElementId>,
        active: bool,
        label: impl Into<SharedString>,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> impl IntoElement {
        Button::new(id)
            .outline()
            .label(label)
            .selected(active)
            .with_size(Size::Small)
            .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx)))
    }

    /// 主题选项按钮。
    fn theme_option(&self, pref: ThemePref, cx: &mut Context<Self>) -> impl IntoElement {
        self.seg_option(
            SharedString::from(format!("theme-{}", pref.as_str())),
            self.theme_pref == pref,
            tr(pref.label_key()),
            cx,
            move |this, window, cx| this.set_theme(pref, window, cx),
        )
    }

    /// 语言选项按钮（语言名用本地写法，不翻译）。
    fn lang_option(
        &self,
        code: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        self.seg_option(
            SharedString::from(format!("lang-{code}")),
            self.language == code,
            label,
            cx,
            move |this, window, cx| this.set_language(code, window, cx),
        )
    }

    fn density_option(&self, density: UiDensity, cx: &mut Context<Self>) -> impl IntoElement {
        self.seg_option(
            SharedString::from(format!("density-{}", density.as_str())),
            self.density == density,
            tr(density.label_key()),
            cx,
            move |this, _window, cx| this.set_density(density, cx),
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
    #[track_caller]
    pub(super) fn about_row(&self, label: String, value: String, pal: Palette) -> impl IntoElement {
        h_flex()
            .w_full()
            .flex_wrap()
            .gap_x_2()
            .justify_between()
            .items_center()
            .py_0p5()
            .child(div().text_color(pal.muted_fg).child(label))
            .child(
                gpui_kit::component::label::Label::new(value)
                    .selectable(true)
                    .text_color(pal.fg),
            )
    }

    fn render_settings_rail(&self, pal: Palette) -> impl IntoElement {
        Sidebar::new("settings-sidebar")
            .w(px(150.))
            .h_full()
            .flex_shrink_0()
            .collapsible(false)
            .child(
                SidebarMenu::new().child(
                    SidebarMenuItem::new(tr("settings.section.general"))
                        .icon(IconName::Settings)
                        .active(true),
                ),
            )
            .border_color(pal.border)
    }

    /// 当前分类的内容区。
    fn render_settings_content(
        &self,
        tab: SettingsTab,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match tab {
            SettingsTab::General => v_flex()
                .gap_4()
                .px_4()
                .py_3()
                .child(
                    self.settings_group(
                        tr("settings.theme"),
                        h_flex()
                            .gap_2()
                            .child(self.theme_option(ThemePref::System, cx))
                            .child(self.theme_option(ThemePref::Light, cx))
                            .child(self.theme_option(ThemePref::Dark, cx)),
                        pal,
                    ),
                )
                .child(
                    self.settings_group(
                        tr("settings.language"),
                        h_flex()
                            .gap_2()
                            .child(self.lang_option("zh-CN", "中文", cx))
                            .child(self.lang_option("en", "English", cx)),
                        pal,
                    ),
                )
                .child(
                    self.settings_group(
                        tr("settings.density"),
                        h_flex()
                            .gap_2()
                            .child(self.density_option(UiDensity::Compact, cx))
                            .child(self.density_option(UiDensity::Comfortable, cx)),
                        pal,
                    ),
                )
                .child(
                    self.settings_group(
                        tr("settings.accent"),
                        h_flex()
                            .flex_wrap()
                            .gap_2()
                            .children(Accent::OPTIONS.map(|accent| {
                                let label = tr(&format!("accent.{}", accent.key));
                                Button::new(accent.key)
                                    .outline()
                                    .label(label)
                                    .selected(self.accent == accent)
                                    .with_size(Size::Small)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.set_accent(accent, window, cx)
                                    }))
                            })),
                        pal,
                    ),
                )
                .into_any_element(),
            SettingsTab::About => v_flex()
                .text_sm()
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

    pub(super) fn open_settings(
        &mut self,
        tab: SettingsTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.has_active_dialog(cx) {
            return;
        }
        let view = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let Some(view) = view.upgrade() else {
                return dialog;
            };
            view.update(cx, |this, cx| this.settings_dialog(dialog, tab, cx))
        });
    }

    fn settings_dialog(&self, dialog: Dialog, tab: SettingsTab, cx: &mut Context<Self>) -> Dialog {
        let about = tab == SettingsTab::About;
        let pal = Palette::from_app(cx);
        dialog
            .centered()
            .width(px(if about { 460. } else { 660. }))
            .bg(pal.surface)
            .title(tr(if about {
                "menu.about"
            } else {
                "settings.title"
            }))
            .child(
                h_flex()
                    .w_full()
                    .items_start()
                    .border_t_1()
                    .border_color(pal.border)
                    .when(!about, |body| body.child(self.render_settings_rail(pal)))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .child(self.render_settings_content(tab, pal, cx)),
                    ),
            )
    }
}
