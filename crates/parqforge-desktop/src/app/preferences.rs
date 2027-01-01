//! App-wide preferences and each window's localized component state.

use gpui_kit::{Context, Window};

use super::{Accent, ParqForgeApp, ThemePref, UiDensity, apply_theme, i18n, tr};
use crate::config::Settings;

impl ParqForgeApp {
    pub(super) fn set_theme(
        &mut self,
        pref: ThemePref,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let settings = cx.global_mut::<Settings>();
        settings.theme = pref.as_str().into();
        settings.save();
        apply_theme(pref, self.accent, window, cx);
        self.sync_preferences(window, cx);
    }

    pub(super) fn set_density(&mut self, density: UiDensity, cx: &mut Context<Self>) {
        let settings = cx.global_mut::<Settings>();
        settings.density = density.as_str().into();
        settings.save();
        self.apply_density(density, cx);
    }

    fn apply_density(&mut self, density: UiDensity, cx: &mut Context<Self>) {
        self.density = density;
        for table in [&self.data_table, &self.schema_view] {
            table.update(cx, |table, cx| {
                table.delegate_mut().set_density(density);
                table.refresh(cx);
                cx.notify();
            });
        }
        cx.notify();
    }

    pub(super) fn set_accent(
        &mut self,
        accent: Accent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let settings = cx.global_mut::<Settings>();
        settings.accent = accent.key.into();
        settings.save();
        apply_theme(self.theme_pref, accent, window, cx);
        self.sync_preferences(window, cx);
    }

    pub(super) fn set_language(&mut self, lang: &str, window: &mut Window, cx: &mut Context<Self>) {
        let language = i18n::normalize_locale(lang);
        let settings = cx.global_mut::<Settings>();
        settings.language = language.into();
        settings.save();
        i18n::apply_locale(language);
        #[cfg(target_os = "macos")]
        super::configure_menus(true, true, cx);
        self.sync_preferences(window, cx);
    }

    pub(super) fn sync_preferences(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = cx.global::<Settings>();
        let theme = ThemePref::from_str(&settings.theme);
        let accent = Accent::from_key(&settings.accent);
        let density = UiDensity::from_str(&settings.density);
        let language = i18n::normalize_locale(&settings.language).to_owned();
        if self.theme_pref != theme || self.accent != accent {
            self.theme_pref = theme;
            self.accent = accent;
            window.refresh();
            cx.notify();
        }
        if self.density != density {
            self.apply_density(density, cx);
        }
        if self.language != language {
            self.language = language;
            self.reload_language(window, cx);
        }
    }

    fn reload_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_os = "macos"))]
        self.reload_menus(cx);
        // 占位符在 InputState 构造时固化，不随 tr() 重渲染更新——切语言后手动重设。
        let ph = tr("find.placeholder");
        self.search
            .update(cx, |s, cx| s.set_placeholder(ph, window, cx));
        self.file_filter.update(cx, |input, cx| {
            input.set_placeholder(tr("sidebar.filter"), window, cx)
        });
        self.refresh_schema(window, cx);
        // 整窗刷新，让 gpui-component 内置文案与本应用文案一并按新 locale 重绘。
        window.refresh();
        cx.notify();
    }
}
