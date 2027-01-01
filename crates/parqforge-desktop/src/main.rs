//! ParqForge desktop entry point.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod activation;
mod app;
mod config;
mod i18n;
mod update;
mod window_state;
mod windows;

rust_i18n::i18n!("locales", fallback = "zh-CN");

use std::path::PathBuf;

use gpui_kit::{
    QuitMode,
    component::{Theme, scroll::ScrollbarMode},
};

// A driven window must not attach to a user's running instance or persist test geometry.
fn driven() -> bool {
    cfg!(all(
        feature = "gui-driver",
        any(debug_assertions, feature = "gui-driver-release")
    )) && std::env::var("GPUI_KIT_DRIVER").is_ok_and(|v| v == "stdin" || v.starts_with("socket:"))
}

fn main() -> anyhow::Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .map(|arg| std::path::absolute(PathBuf::from(arg)))
        .transpose()?;

    #[cfg(windows)]
    let requests = if driven() {
        None
    } else {
        match activation::start(path.as_deref()) {
            Ok(Some(requests)) => Some(requests),
            Ok(None) => return Ok(()),
            Err(error) => {
                activation::report_error(&error.to_string());
                return Err(error.into());
            }
        }
    };

    let app = gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .with_quit_mode(QuitMode::LastWindowClosed);
    app.run(move |cx| {
        gpui_kit::init(cx);
        Theme::set_scrollbar_mode(ScrollbarMode::Hover, cx);
        cx.set_global(config::Settings::load());
        app::init(cx);
        windows::init(cx);
        cx.spawn(async move |cx| {
            let source = match path {
                Some(path) => Some(windows::Source::resolve(path, cx).await),
                None => None,
            };
            let first = cx.update(|cx| windows::open_first(source, cx));
            if let Err(error) = first.await {
                eprintln!("ParqForge could not open its first window: {error:#}");
                cx.update(|cx| cx.quit());
                return;
            }
            cx.update(|cx| cx.activate(true));

            #[cfg(windows)]
            if let Some(requests) = requests {
                while let Ok(request) = requests.recv().await {
                    let source = match request.path {
                        Some(path) => Some(windows::Source::resolve(path, cx).await),
                        None => None,
                    };
                    let opening = cx.update(|cx| windows::open_external(source, cx));
                    if let Some(opening) = opening
                        && !windows::finish(opening).await
                    {
                        continue;
                    }
                    let _ = request.handled.send(());
                }
            }
        })
        .detach();
    });
    Ok(())
}
