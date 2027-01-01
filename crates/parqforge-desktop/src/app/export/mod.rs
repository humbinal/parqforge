//! A per-window modal with a frozen preview and one cancellable export.
mod form;
mod model;
mod task;

use super::{ParqForgeApp, tr};
use crate::{
    config::{ExportPreferences, FileFormat, Settings},
    windows,
};
use gpui_kit::{
    App, Context, Entity, Focusable, Window,
    component::{
        ActiveTheme, IndexPath, WindowExt,
        input::{InputEvent, InputState},
        select::{SelectEvent, SelectState},
    },
    prelude::*,
    px,
};
use model::{Field, Scope, Snapshot};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering::Relaxed},
    time::{Duration, Instant},
};
use task::{Job, Progress, Receipt};

impl ParqForgeApp {
    pub(super) fn open_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.preview_ready() || window.has_active_dialog(cx) {
            return;
        }
        if self.lookup.pending.is_some() {
            super::notice::warn("export.search_pending", window, cx);
            return;
        }
        let Some(snapshot) = Snapshot::capture(self, cx) else {
            return;
        };
        let panel = cx.new(|cx| Export::new(snapshot, window, cx));
        window.open_dialog(cx, move |dialog, _, cx| {
            let state = panel.read(cx);
            let busy = state.running();
            let cancel = panel.clone();
            let confirm = panel.clone();
            dialog
                .centered()
                .width(px(532.))
                .p_3()
                .bg(cx.theme().colors.list)
                .title(form::title(&panel, cx))
                .on_cancel(move |_, window, cx| {
                    cancel.update(cx, |this, cx| this.cancel(window, cx))
                })
                .on_ok(move |_, window, cx| {
                    confirm.update(cx, |this, cx| this.confirm_key(window, cx))
                })
                .overlay_closable(false)
                .keyboard(!busy)
                // The field picker has its own back action, never a dialog dismissal.
                .close_button(!busy && !matches!(state.stage, Stage::Fields { .. }))
                .child(panel.clone())
        });
    }
}

enum Stage {
    Configure,
    Fields {
        original: Vec<bool>,
    },
    Confirm(PathBuf),
    Writing {
        path: PathBuf,
        start: Instant,
        progress: Arc<Progress>,
        _ticker: gpui_kit::Task<()>,
    },
    Done(Receipt),
}

struct Export {
    data: Arc<Snapshot>,
    scopes: Vec<Scope>,
    scope: Scope,
    scope_select: Entity<SelectState<Vec<String>>>,
    options: ExportPreferences,
    path: Entity<InputState>,
    search: Entity<InputState>,
    field_scroll: gpui_kit::UniformListScrollHandle,
    fields: Vec<Field>,
    selected: Vec<bool>,
    matching: Vec<usize>,
    advanced: bool,
    schema_pending: bool,
    error: Option<String>,
    stage: Stage,
}

impl Export {
    fn new(data: Snapshot, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let options = cx.global::<Settings>().export;
        let (scopes, scope) = data.scopes();
        let labels = scopes
            .iter()
            .map(|s| s.label(data.filtered))
            .collect::<Vec<_>>();
        let selected = scopes.iter().position(|s| *s == scope).map(IndexPath::new);
        let scope_select = cx.new(|cx| SelectState::new(labels, selected, window, cx));
        cx.subscribe_in(
            &scope_select,
            window,
            |this, select, event: &SelectEvent<Vec<String>>, window, cx| {
                if let SelectEvent::Confirm(Some(_)) = event
                    && let Some(index) = select.read(cx).selected_index(cx)
                {
                    this.change_scope(this.scopes[index.row], window, cx);
                }
            },
        )
        .detach();
        let dir = directories::UserDirs::new()
            .and_then(|d| d.download_dir().map(Path::to_owned))
            .or_else(|| data.root.parent().map(Path::to_owned))
            .unwrap_or_default();
        let suggested = dir.join(format!(
            "{}.{}",
            data.default_name(scope),
            options.format.extension()
        ));
        let path = cx.new(|cx| {
            InputState::new(window, cx).default_value(suggested.to_string_lossy().into_owned())
        });
        cx.subscribe(&path, |this, _, event, cx| {
            if let InputEvent::Change = event
                && !this.fields.is_empty()
                && this.error.take().is_some()
            {
                cx.notify();
            }
        })
        .detach();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr("export.search")));
        cx.subscribe(&search, |this, _, event, cx| {
            if let InputEvent::Change = event {
                this.filter(cx);
            }
        })
        .detach();
        let mut this = Self {
            data: Arc::new(data),
            scopes,
            scope,
            scope_select,
            path,
            search,
            options,
            fields: Vec::new(),
            selected: Vec::new(),
            matching: Vec::new(),
            field_scroll: Default::default(),
            advanced: false,
            schema_pending: false,
            error: None,
            stage: Stage::Configure,
        };
        this.set_fields(Field::list(&this.data.pages.info), cx);
        this
    }

    fn running(&self) -> bool {
        matches!(self.stage, Stage::Writing { .. })
    }

    fn edit_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stage = Stage::Fields {
            original: self.selected.clone(),
        };
        self.search.update(cx, |s, cx| s.set_value("", window, cx));
        self.filter(cx);
        window.refresh();
    }

    fn return_to_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stage = Stage::Configure;
        window.refresh();
        cx.notify();
    }

    // Escape, the close icon and Cancel all leave only the current step.
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match &mut self.stage {
            Stage::Fields { original } => self.selected = std::mem::take(original),
            Stage::Confirm(_) => {}
            Stage::Writing { .. } => return false,
            Stage::Configure | Stage::Done(_) => return true,
        }
        self.return_to_form(window, cx);
        false
    }

    fn confirm_key(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.stage {
            Stage::Fields { .. } => self.return_to_form(window, cx),
            Stage::Configure if self.path.read(cx).focus_handle(cx).is_focused(window) => {
                self.start(window, cx)
            }
            Stage::Done(_) => return true,
            // Replacing a file needs an explicit confirmation.
            Stage::Configure | Stage::Confirm(_) | Stage::Writing { .. } => {}
        }
        false
    }

    fn filter(&mut self, cx: &mut Context<Self>) {
        self.field_scroll
            .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
        let query = self.search.read(cx).value().to_lowercase();
        self.matching = self
            .fields
            .iter()
            .enumerate()
            .filter(|(_, f)| query.is_empty() || f.name.to_lowercase().contains(&query))
            .map(|(i, _)| i)
            .collect();
        cx.notify();
    }

    fn set_fields(&mut self, mut fields: Vec<Field>, cx: &mut Context<Self>) {
        if self.scope == Scope::Range
            && let Some(cols) = &self.data.range
        {
            fields.retain(|f| cols.contains(&f.index));
        }
        self.fields = fields;
        self.selected = vec![true; self.fields.len()];
        self.filter(cx);
    }

    fn change_scope(&mut self, next: Scope, window: &mut Window, cx: &mut Context<Self>) {
        if next == self.scope {
            return;
        }
        let mut path = self.destination(cx);
        if path.file_stem().and_then(|s| s.to_str()) == Some(&self.data.default_name(self.scope)) {
            path.set_file_name(format!(
                "{}.{}",
                self.data.default_name(next),
                self.options.format.extension()
            ));
            self.set_path(path, window, cx);
        }
        self.scope = next;
        self.error = None;
        self.schema_pending = next == Scope::Dataset && self.data.current != Scope::Dataset;
        if !self.schema_pending {
            self.set_fields(Field::list(&self.data.pages.info), cx);
            return;
        }
        // A single file omits Hive fields. Read the dataset's representative
        // schema only on demand, without counting every file a second time.
        self.set_fields(Vec::new(), cx);
        let data = self.data.clone();
        let task = cx.background_executor().spawn(async move {
            parqforge_core::schema_only(&data.dataset()).map(|s| Field::list(&s))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if !this.schema_pending {
                    return;
                }
                this.schema_pending = false;
                match result {
                    Ok(fields) => this.set_fields(fields, cx),
                    Err(e) => this.error = Some(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn destination(&self, cx: &App) -> PathBuf {
        PathBuf::from(self.path.read(cx).value().to_string())
    }

    fn set_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.path.update(cx, |s, cx| {
            s.set_value(path.to_string_lossy().into_owned(), window, cx)
        });
        self.error = None;
        cx.notify();
    }

    fn change_format(&mut self, format: FileFormat, window: &mut Window, cx: &mut Context<Self>) {
        self.options.format = format;
        let mut path = self.destination(cx);
        if path.file_name().is_some() {
            path.set_extension(format.extension());
            self.set_path(path, window, cx);
        }
        cx.notify();
    }

    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.destination(cx);
        let dir = path
            .parent()
            .filter(|p| p.is_absolute())
            .unwrap_or(Path::new("."));
        let rx = cx.prompt_for_new_path(dir, path.file_name().and_then(|s| s.to_str()));
        cx.spawn_in(window, async move |this, cx| {
            let result = rx.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(Ok(Some(path))) => this.set_path(path, window, cx),
                Ok(Ok(None)) => (),
                _ => {
                    this.error = Some(tr("export.browse_error"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (mut path, replace) = match &self.stage {
            Stage::Configure => (self.destination(cx), false),
            Stage::Confirm(path) => (path.clone(), true),
            _ => return,
        };
        let format = self.options.format;
        if path.file_name().is_some() && path.extension().is_none() {
            path.set_extension(format.extension());
            self.set_path(path.clone(), window, cx);
        }
        if !path.is_absolute() || !format.accepts(&path) || path == self.data.path() {
            self.error =
                Some(rust_i18n::t!("export.invalid", ext => format.extension()).to_string());
            cx.notify();
            return;
        }
        let fields = self
            .fields
            .iter()
            .zip(&self.selected)
            .filter(|(_, picked)| **picked)
            .map(|(field, _)| field.clone())
            .collect::<Vec<_>>();
        if fields.is_empty() {
            return;
        }
        let job = Job {
            data: self.data.clone(),
            scope: self.scope,
            fields,
            path: path.clone(),
            options: self.options,
            replace,
        };
        let progress = Arc::new(Progress::default());
        // Dropping this stage stops the timer, including on immediate retry.
        let executor = cx.background_executor().clone();
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                executor.timer(Duration::from_millis(150)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });
        self.stage = Stage::Writing {
            _ticker: ticker,
            path: path.clone(),
            start: Instant::now(),
            progress: progress.clone(),
        };
        self.error = None;
        windows::set_exporting(window, true, cx);
        window.refresh();
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            if !replace && job.path.is_file() {
                return Ok(None);
            }
            job.run(&progress).map(Some)
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                windows::set_exporting(window, false, cx);
                let cancelled = matches!(&this.stage, Stage::Writing { progress, .. } if progress.cancelled.load(Relaxed));
                this.stage = match result {
                    Ok(Some(receipt)) => {
                        let settings = cx.global_mut::<Settings>();
                        settings.export = this.options;
                        settings.save();
                        Stage::Done(receipt)
                    }
                    _ if cancelled => Stage::Configure,
                    Ok(None) => Stage::Confirm(path),
                    Err(error) => {
                        this.error = Some(format!("{} · {error:#}", tr("export.failed")));
                        Stage::Configure
                    }
                };
                window.refresh();
                cx.notify();
            });
        }).detach();
    }
}
