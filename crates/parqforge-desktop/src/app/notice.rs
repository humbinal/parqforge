//! Keep repeated copy confirmations in a single, short-lived toast.
use super::tr;
use gpui_kit::{
    App, ClipboardItem, Window,
    base::TestSupportExt as _,
    component::{
        WindowExt,
        notification::{Notification, NotificationType},
    },
    div,
    prelude::*,
    px,
};
use std::time::Duration;

struct Copied;

pub(super) fn copy(text: String, message: &str, window: &mut Window, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    copied(message, window, cx);
}

pub(super) fn copied(message: &str, window: &mut Window, cx: &mut App) {
    // A stable ID replaces the previous confirmation and restarts its timer.
    window.push_notification(
        notice("copy-notice", message, NotificationType::Success)
            .id::<Copied>()
            .timeout(Some(Duration::from_secs(1))),
        cx,
    );
}

pub(super) fn warn(message: &str, window: &mut Window, cx: &mut App) {
    window.push_notification(
        notice("info-notice", message, NotificationType::Info)
            .timeout(Some(Duration::from_secs(3))),
        cx,
    );
}

pub(super) fn error(message: &str, window: &mut Window, cx: &mut App) {
    window.push_notification(notice("error-notice", message, NotificationType::Error), cx);
}

fn notice(id: &'static str, message: &str, kind: NotificationType) -> Notification {
    let text = tr(message);
    let closable = !matches!(kind, NotificationType::Success);
    let padding = if closable { 60. } else { 44. };
    let width = unicode_width::UnicodeWidthStr::width(text.as_str()) as f32 * 6.6 + padding;
    Notification::new()
        .with_type(kind)
        .w(px(width.clamp(86., 360.)))
        .mx_auto()
        .py_1()
        .px_2()
        .closable(closable)
        .when(closable, |note| note.pr_6())
        .gap_1p5()
        .content(move |_, _, _| {
            div()
                .id(id)
                .role(gpui_kit::Role::Status)
                .aria_label(text.clone())
                .text_xs()
                .line_height(px(20.))
                .child(text.clone())
                .test_support()
                .into_any_element()
        })
}
