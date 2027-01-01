//! Window lifecycle and routing for user and OS open requests.

use std::path::{Path, PathBuf};

use gpui_kit::{
    AnyWindowHandle, App, DisplayId, Entity, Global, Task, WeakEntity, Window, WindowBounds,
    WindowOptions, component::TitleBar, prelude::*,
};

use crate::{
    app::ParqForgeApp,
    config::{Settings, WindowPlacement},
    window_state,
};

pub(crate) struct Source {
    pub path: PathBuf,
    #[cfg(windows)]
    identity: PathBuf,
}

impl Source {
    pub async fn resolve(path: PathBuf, cx: &gpui_kit::AsyncApp) -> Self {
        cx.background_executor()
            .spawn(async move {
                let path = std::path::absolute(&path).unwrap_or(path);
                Self {
                    #[cfg(windows)]
                    identity: path.canonicalize().unwrap_or_else(|_| path.clone()),
                    path,
                }
            })
            .await
    }

    #[cfg(windows)]
    fn matches(&self, source: &Self) -> bool {
        self.path == source.path || self.identity == source.identity
    }
}

type Geometry = (WindowBounds, Option<DisplayId>);
type Opening = Task<anyhow::Result<(AnyWindowHandle, Entity<ParqForgeApp>)>>;

#[derive(Clone)]
struct Workbench {
    handle: AnyWindowHandle,
    view: WeakEntity<ParqForgeApp>,
    position: WindowPlacement,
    exporting: bool,
}

#[derive(Default)]
struct Windows {
    // Most recently activated window first.
    workbenches: Vec<Workbench>,
}

impl Global for Windows {}

pub(crate) fn init(cx: &mut App) {
    cx.set_global(Windows::default());
    cx.on_window_closed(|cx, id| {
        let windows = &mut cx.global_mut::<Windows>().workbenches;
        if let Some(index) = windows
            .iter()
            .position(|entry| entry.handle.window_id() == id)
        {
            let closed = windows.remove(index);
            window_state::save(closed.position, cx);
        }
    })
    .detach();
}

fn active(handle: AnyWindowHandle, cx: &mut App) {
    let windows = &mut cx.global_mut::<Windows>().workbenches;
    if let Some(index) = windows.iter().position(|entry| entry.handle == handle) {
        windows[..=index].rotate_right(1);
    }
}

pub(crate) fn set_exporting(window: &Window, busy: bool, cx: &mut App) {
    if let Some(entry) = cx
        .global_mut::<Windows>()
        .workbenches
        .iter_mut()
        .find(|entry| entry.handle == window.window_handle())
    {
        entry.exporting = busy;
    }
}

// A running file transaction must finish or acknowledge cancellation before
// its window (possibly the last window in the process) can be destroyed.
fn can_close(window: &Window, cx: &mut App) -> bool {
    if cx
        .global::<Windows>()
        .workbenches
        .iter()
        .any(|entry| entry.handle == window.window_handle() && entry.exporting)
    {
        return false;
    }
    snapshot(window, cx);
    true
}

pub(crate) fn close(window: &mut Window, cx: &mut App) {
    if can_close(window, cx) {
        window.remove_window();
    }
}

pub(crate) fn snapshot(window: &Window, cx: &mut App) {
    if let Some(position) = window_state::placement(window, cx)
        && let Some(entry) = cx
            .global_mut::<Windows>()
            .workbenches
            .iter_mut()
            .find(|entry| entry.handle == window.window_handle())
    {
        entry.position = position;
    }
}

fn create(source: Option<Source>, geometry: Geometry, cx: &mut App) -> Opening {
    let (bounds, display_id) = geometry;
    gpui_kit::open_window(
        WindowOptions {
            window_bounds: Some(bounds),
            window_min_size: Some(window_state::minimum_size()),
            display_id,
            ..TitleBar::window_options()
        },
        cx,
        move |window, cx| {
            window.set_window_title("ParqForge");
            let handle = window.window_handle();
            let view = cx.new(|cx| {
                let this = ParqForgeApp::new(source, window, cx);
                cx.observe_window_bounds(window, |_, window, cx| snapshot(window, cx))
                    .detach();
                cx.observe_window_visibility(window, |_, _, window, cx| snapshot(window, cx))
                    .detach();
                cx.observe_window_activation(window, |_, window, cx| {
                    if window.is_window_active() {
                        active(window.window_handle(), cx);
                    }
                })
                .detach();
                this
            });
            cx.global_mut::<Windows>().workbenches.insert(
                0,
                Workbench {
                    handle,
                    view: view.downgrade(),
                    position: window_state::from_bounds(bounds),
                    exporting: false,
                },
            );
            window.on_window_should_close(cx, |window, cx| can_close(window, cx));
            view
        },
    )
}

pub(crate) fn open_first(source: Option<Source>, cx: &mut App) -> Opening {
    let geometry = window_state::initial_bounds(cx.global::<Settings>().window, cx);
    create(source, geometry, cx)
}

impl Workbench {
    fn update<R>(
        &self,
        cx: &mut App,
        f: impl FnOnce(&mut ParqForgeApp, &mut Window, &mut gpui_kit::Context<ParqForgeApp>) -> R,
    ) -> Option<R> {
        let view = self.view.upgrade()?;
        self.handle
            .update(cx, |_, window, cx| {
                view.update(cx, |view, cx| f(view, window, cx))
            })
            .ok()
    }

    fn cascade(&self, cx: &mut App) -> Option<Geometry> {
        self.handle
            .update(cx, |_, window, cx| {
                let placement = window_state::placement(window, cx).unwrap_or(self.position);
                window_state::cascaded_bounds(placement, window, cx)
            })
            .ok()
    }
}

pub(crate) fn open_from(origin: &Window, path: &Path, cx: &mut App) {
    let origin = origin.window_handle();
    let path = path.to_path_buf();
    cx.spawn(async move |cx| {
        let source = Source::resolve(path, cx).await;
        let opened = cx.update(|cx| {
            let entry = cx
                .global::<Windows>()
                .workbenches
                .iter()
                .find(|entry| entry.handle == origin)?
                .clone();
            if entry.view.upgrade()?.read(cx).source().is_none() {
                entry.update(cx, |view, window, cx| view.open_source(source, window, cx));
                None
            } else {
                let geometry = entry.cascade(cx)?;
                Some(create(Some(source), geometry, cx))
            }
        });
        if let Some(task) = opened {
            finish(task).await;
        }
    })
    .detach();
}

#[cfg(windows)]
pub(crate) fn open_external(source: Option<Source>, cx: &mut App) -> Option<Opening> {
    let windows = cx.global::<Windows>().workbenches.clone();
    let Some(source) = source else {
        if let Some(entry) = windows.first() {
            entry
                .handle
                .update(cx, |_, window, _| window.activate_window())
                .ok();
        }
        return None;
    };

    let mut empty = None;
    for entry in &windows {
        let Some(view) = entry.view.upgrade() else {
            continue;
        };
        match view.read(cx).source() {
            Some(open) if open.matches(&source) => {
                entry
                    .handle
                    .update(cx, |_, window, _| window.activate_window())
                    .ok();
                return None;
            }
            None if empty.is_none() => empty = Some(entry),
            _ => {}
        }
    }
    if let Some(entry) = empty {
        entry.update(cx, |view, window, cx| {
            view.open_source(source, window, cx);
            window.activate_window();
        });
        return None;
    }
    Some(match windows.first().and_then(|entry| entry.cascade(cx)) {
        Some(geometry) => create(Some(source), geometry, cx),
        None => open_first(Some(source), cx),
    })
}

pub(crate) async fn finish(window: Opening) -> bool {
    if let Err(error) = window.await {
        eprintln!("ParqForge could not open a window: {error:#}");
        return false;
    }
    true
}
