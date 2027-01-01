//! Theme tokens and user-selectable appearance preferences.
use gpui_kit::component::{ActiveTheme, Colorize, Size, Theme, ThemeMode, v_flex};
use gpui_kit::{Anchor, App, Div, Hsla, Window, prelude::*, px, rgb};

pub(super) const TITLE_BAR_HEIGHT: f32 = 38.;

/// 主题偏好：跟随系统 / 浅色 / 深色。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ThemePref {
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum UiDensity {
    Compact,
    Comfortable,
}

impl UiDensity {
    pub(super) fn from_str(value: &str) -> Self {
        if value == "comfortable" {
            Self::Comfortable
        } else {
            Self::Compact
        }
    }

    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Comfortable => "comfortable",
        }
    }

    pub(super) fn component_size(self) -> Size {
        Size::Size(px(if self == Self::Compact { 28. } else { 44. }))
    }

    pub(super) fn header_height(self) -> f32 {
        if self == Self::Compact { 36. } else { 48. }
    }

    pub(super) fn toggled(self) -> Self {
        match self {
            Self::Compact => Self::Comfortable,
            Self::Comfortable => Self::Compact,
        }
    }

    pub(super) fn label_key(self) -> &'static str {
        match self {
            Self::Compact => "density.compact",
            Self::Comfortable => "density.comfortable",
        }
    }
}

impl ThemePref {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            ThemePref::System => "system",
            ThemePref::Light => "light",
            ThemePref::Dark => "dark",
        }
    }

    pub(super) fn from_str(s: &str) -> Self {
        match s.trim() {
            "light" => ThemePref::Light,
            "dark" => ThemePref::Dark,
            _ => ThemePref::System,
        }
    }

    /// 主题选项的 i18n 文案键。
    pub(super) fn label_key(self) -> &'static str {
        match self {
            ThemePref::System => "theme.system",
            ThemePref::Light => "theme.light",
            ThemePref::Dark => "theme.dark",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Accent {
    pub(super) key: &'static str,
    pub(super) light: u32,
    pub(super) dark: u32,
    pub(super) light_tint: u32,
    pub(super) dark_tint: u32,
}

impl Accent {
    pub(super) const OPTIONS: [Self; 4] = [
        Self {
            key: "indigo",
            light: 0x4b5dc9,
            dark: 0x9ba8ff,
            light_tint: 0xeef0ff,
            dark_tint: 0x272e50,
        },
        Self {
            key: "teal",
            light: 0x06766b,
            dark: 0x61d6c5,
            light_tint: 0xe4f6f2,
            dark_tint: 0x1b3937,
        },
        Self {
            key: "violet",
            light: 0x8544ba,
            dark: 0xd2a0ff,
            light_tint: 0xf5ebff,
            dark_tint: 0x362849,
        },
        Self {
            key: "orange",
            light: 0xad4f1d,
            dark: 0xffaa78,
            light_tint: 0xffeee4,
            dark_tint: 0x452e26,
        },
    ];

    pub(super) fn from_key(key: &str) -> Self {
        Self::OPTIONS
            .into_iter()
            .find(|accent| accent.key == key)
            .unwrap_or(Self::OPTIONS[0])
    }
}

/// 应用主题偏好到全局 Theme。
pub(super) fn apply_theme(pref: ThemePref, accent: Accent, window: &mut Window, cx: &mut App) {
    match pref {
        ThemePref::System => Theme::sync_system_appearance(Some(window), cx),
        ThemePref::Light => Theme::change(ThemeMode::Light, Some(window), cx),
        ThemePref::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
    }
    Theme::update(cx, |theme| {
        theme.notification.placement = Anchor::TopCenter;
        theme.notification.margins.top = px(TITLE_BAR_HEIGHT + 6.);
        let dark = theme.mode == ThemeMode::Dark;
        let tone = |light, night| -> Hsla { rgb(if dark { night } else { light }).into() };
        let tint = tone(accent.light_tint, accent.dark_tint);
        let accent = tone(accent.light, accent.dark);
        theme.background = tone(0xf4f6fa, 0x111319);
        theme.foreground = tone(0x20232b, 0xeef0f6);
        theme.sidebar = tone(0xf8f9fc, 0x151820);
        theme.colors.list = tone(0xffffff, 0x191c24);
        theme.title_bar = theme.sidebar;
        theme.border = tone(0xe3e6ed, 0x292d38);
        theme.muted_foreground = tone(0x626b7c, 0xadb6c6);
        theme.danger = tone(0xb32438, 0xff9296);
        if dark {
            // Kit derives the fill of outlined buttons and inputs from this border.
            theme.input = rgb(0x465164).into();
            theme.popover = rgb(0x202632).into();
            theme.list_hover = rgb(0x2b3341).into();
        }
        theme.link = accent;
        theme.ring = accent;
        theme.accent = tint;
        theme.accent_foreground = accent;
        // Buttons use dedicated tokens, while checkboxes use the shared primary palette.
        let pressed = |amount| {
            if dark {
                accent.lighten(amount)
            } else {
                accent.darken(amount)
            }
        };
        theme.primary = accent;
        theme.primary_hover = pressed(0.08);
        theme.primary_active = pressed(0.15);
        theme.primary_foreground = tone(0xffffff, 0x111319);
        theme.button_primary = theme.primary;
        theme.button_primary_hover = theme.primary_hover;
        theme.button_primary_active = theme.primary_active;
        theme.button_primary_foreground = theme.primary_foreground;
        theme.progress_bar = accent;
        theme.sidebar_accent = tint;
        theme.sidebar_accent_foreground = accent;
        // DataTable paints the selected-cell fill over the text.
        theme.table_active = accent.opacity(0.14);
        theme.table_active_border = accent;
        theme.table_head = theme.sidebar;
        theme.table_even = tone(0xf9faff, 0x1c2029);
        theme.table_row_border = theme.border;
        theme.title_bar_border = theme.border;
        theme.status_bar_border = theme.border;
        theme.list_active = tint;
        theme.tab_active = tint;
        theme.tab_active_foreground = accent;
    });
}
#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub(super) bg: Hsla,
    pub(super) fg: Hsla,
    pub(super) surface: Hsla,
    pub(super) sidebar: Hsla,
    pub(super) muted: Hsla,
    pub(super) muted_fg: Hsla,
    pub(super) border: Hsla,
    pub(super) accent: Hsla,
    /// 链接文字色（可读的强调前景色，区别于用作背景的 accent）。
    pub(super) link: Hsla,
    pub(super) title_bar: Hsla,
    pub(super) danger: Hsla,
    pub(super) success: Hsla,
}
impl Palette {
    pub(super) fn from_app(cx: &App) -> Self {
        let t = cx.theme();
        Self {
            bg: t.background,
            fg: t.foreground,
            surface: t.colors.list,
            sidebar: t.colors.sidebar,
            muted: t.muted,
            muted_fg: t.muted_foreground,
            border: t.border,
            accent: t.accent,
            link: t.link,
            title_bar: t.title_bar,
            danger: t.danger,
            success: t.success,
        }
    }

    pub(super) fn card(self) -> Div {
        v_flex()
            .overflow_hidden()
            .rounded(px(10.))
            .bg(self.surface)
            .border_1()
            .border_color(self.border)
    }
}
