//! The dialog owns focus and dismissal. Its pages share a single export draft.
use super::{Export, FileFormat, Stage, tr};
use crate::{
    app::{
        metadata::{group_int, human_size, row_count_label},
        path_text::PathText,
        tool_button,
    },
    config::Delimiter,
};
use gpui_kit::{
    AnyElement, App, Context, Div, Entity, Window,
    base::TestSupportExt as _,
    component::{
        ActiveTheme, Disableable, FocusableExt, Icon, IconName, Selectable, Sizable, Size,
        WindowExt,
        button::{Button, ButtonGroup, ButtonVariants},
        checkbox::Checkbox,
        collapsible::Collapsible,
        h_flex,
        input::Input,
        progress::Progress,
        scroll::{ScrollableElement, Scrollbar},
        select::Select,
        v_flex,
    },
    div,
    prelude::*,
    px, uniform_list,
};
use std::{path::Path, sync::atomic::Ordering::Relaxed, time::Duration};

const LABEL_WIDTH: f32 = 80.;
const OPTION_INDENT: f32 = 16.;

pub(super) fn title(panel: &Entity<Export>, cx: &App) -> Div {
    let title = h_flex().h_5().gap_1p5().text_sm();
    match &panel.read(cx).stage {
        Stage::Fields { .. } => {
            let panel = panel.clone();
            title
                .w_full()
                .child(div().flex_1().child(tr("export.pick_fields")))
                .child(
                    tool_button("export-fields-close")
                        .ghost()
                        .with_size(Size::Small)
                        .icon(IconName::Close)
                        .mr(-px(4.))
                        .mt(-px(4.))
                        .accessibility_label(tr("export.cancel_fields"))
                        .tooltip(tr("export.cancel_fields"))
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            panel.update(cx, |this, cx| this.cancel(window, cx));
                        }),
                )
        }
        Stage::Writing { .. } => title.child(tr("export.writing")),
        Stage::Done(_) => title
            .child(
                Icon::new(IconName::CircleCheck)
                    .size(px(15.))
                    .text_color(cx.theme().success),
            )
            .child(status("export-success", tr("export.done"))),
        Stage::Configure | Stage::Confirm(_) => title.child(tr("export.title")),
    }
}

fn label(key: &str) -> Div {
    div().w(px(LABEL_WIDTH)).flex_none().child(tr(key))
}

// Keep the toolbar's 24 px hit target with the same type as the path bar.
fn button(id: &'static str) -> Button {
    tool_button(id).with_size(Size::XSmall).h_6().px_2()
}

fn action(id: &'static str, key: &str) -> Button {
    button(id).min_w(px(56.)).label(tr(key))
}

fn footer(cx: &App) -> Div {
    h_flex()
        .flex_none()
        .pt_2()
        .gap_2()
        .justify_end()
        .border_t_1()
        .border_color(cx.theme().border)
}

fn status(id: &'static str, text: String) -> impl IntoElement {
    div()
        .id(id)
        .role(gpui_kit::Role::Status)
        .aria_label(text.clone())
        .child(text)
        .test_support()
}

fn elapsed(duration: Duration) -> String {
    match duration.as_millis() {
        0 => "<1 ms".into(),
        ms @ 1..=999 => format!("{ms} ms"),
        _ => format!("{:.2} s", duration.as_secs_f64()),
    }
}

fn metrics(rows: Option<usize>, cols: usize) -> String {
    let rows = rows
        .map(row_count_label)
        .unwrap_or_else(|| tr("export.all_rows"));
    let cols = if cols == 1 {
        tr("status.one_column")
    } else {
        rust_i18n::t!("status.columns", n => group_int(cols)).to_string()
    };
    format!("{rows}  ·  {cols}")
}

fn dismiss(id: &'static str, key: &str) -> Button {
    action(id, key).on_click(|_, window, cx| window.close_dialog(cx))
}

fn path_text(path: &Path) -> impl IntoElement {
    let text = path.to_string_lossy().into_owned();
    div()
        .flex_1()
        .min_w_0()
        .text_xs()
        .line_height(px(17.))
        .id("export-source-path")
        .max_h(px(51.))
        .overflow_y_scroll()
        .child(PathText::new(&text))
        .tooltip(move |window, cx| {
            gpui_kit::component::tooltip::Tooltip::new(text.clone()).build(window, cx)
        })
}

impl Render for Export {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let height = (f32::from(window.viewport_size().height) - 90.).max(215.);
        let body = match &self.stage {
            Stage::Fields { .. } => self.field_picker(height, cx),
            Stage::Configure => self.configure(height, cx),
            Stage::Confirm(path) => self.confirm(path, cx),
            Stage::Writing { .. } => self.progress(cx),
            Stage::Done(receipt) => {
                let path = receipt.path.clone();
                v_flex()
                    .gap_2()
                    .child(h_flex().child(path_text(&receipt.path)))
                    .child(div().text_color(cx.theme().muted_foreground).child(format!(
                        "{}  ·  {}  ·  {}",
                        metrics(Some(receipt.rows), receipt.columns),
                        human_size(receipt.size),
                        elapsed(receipt.elapsed)
                    )))
                    .child(
                        footer(cx)
                            .child(
                                action("export-reveal", "export.reveal")
                                    .outline()
                                    .on_click(move |_, _, cx| cx.reveal_path(&path)),
                            )
                            .child(dismiss("export-finish", "export.finish").primary()),
                    )
                    .into_any_element()
            }
        };
        v_flex()
            .w_full()
            .min_w_0()
            .text_xs()
            .line_height(px(18.))
            .child(body)
    }
}

impl Export {
    fn selected_count(&self) -> usize {
        self.selected.iter().filter(|b| **b).count()
    }

    fn field_summary(&self, count: usize) -> String {
        rust_i18n::t!("export.field_count", n => count, total => self.fields.len()).to_string()
    }

    fn configure(&self, height: f32, cx: &mut Context<Self>) -> AnyElement {
        let count = self.selected_count();
        let source = self.data.source_path(self.scope);
        let hint =
            self.data.page_rows(self.scope).is_none() && (self.data.filtered || self.data.sorted);
        let format = self.options.format;
        let formats = ButtonGroup::new("export-formats")
            .outline()
            .w_full()
            .children(
                [FileFormat::Csv, FileFormat::Json, FileFormat::Jsonl].map(|value| {
                    let id = match value {
                        FileFormat::Csv => "export-csv",
                        FileFormat::Json => "export-json",
                        FileFormat::Jsonl => "export-jsonl",
                    };
                    button(id)
                        .flex_1()
                        .label(value.extension().to_uppercase())
                        .selected(value == format)
                        .when(value == format, |button| {
                            button
                                .bg(cx.theme().list_active)
                                .text_color(cx.theme().link)
                        })
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.change_format(value, window, cx)
                        }))
                }),
            );
        let scope = Select::new(&self.scope_select)
            .id("export-scope")
            .accessibility_id("export-scope")
            .accessibility_label(tr("export.scope"))
            .with_size(Size::XSmall)
            .h_6()
            .px_2()
            .focus_ring(false);
        let fields = button("export-fields")
            .outline()
            .label(if self.schema_pending {
                tr("export.loading")
            } else {
                self.field_summary(count)
            })
            .child(Icon::new(IconName::ChevronRight).size(px(12.)))
            .disabled(self.fields.is_empty())
            .on_click(cx.listener(|this, _, window, cx| this.edit_fields(window, cx)));
        let form = v_flex()
            .gap_2()
            .w_full()
            .min_w_0()
            .child(
                h_flex()
                    .items_start()
                    .child(label("export.source"))
                    .child(path_text(&source)),
            )
            .child(
                h_flex()
                    .child(label("export.scope"))
                    .child(div().flex_1().min_w_0().child(scope)),
            )
            .when(hint, |el| {
                el.child(
                    div()
                        .ml(px(LABEL_WIDTH))
                        .text_color(cx.theme().muted_foreground)
                        .child(tr("export.original")),
                )
            })
            .child(
                h_flex()
                    .child(label("export.format"))
                    .child(div().flex_1().child(formats)),
            )
            .child(h_flex().child(label("export.fields")).child(fields))
            .when(format != FileFormat::Jsonl, |el| {
                el.child(self.options_panel(cx))
            });
        // Keep the file name, any error and the actions visible on short windows.
        v_flex()
            .max_h(px(height))
            .gap_2()
            .child(
                div()
                    .min_h_0()
                    .child(form)
                    .overflow_y_scrollbar()
                    .id("export-options"),
            )
            .child(
                h_flex()
                    .flex_none()
                    .child(label("export.path"))
                    .child(
                        div().flex_1().min_w_0().mr_2().child(
                            Input::new(&self.path)
                                .with_size(Size::Small)
                                .text_xs()
                                .focus_ring(false)
                                .id("export-path")
                                .accessibility_id("export-path")
                                .aria_label(tr("export.path")),
                        ),
                    )
                    .child(
                        button("export-browse")
                            .outline()
                            .label(tr("export.browse"))
                            .on_click(cx.listener(|this, _, window, cx| this.browse(window, cx))),
                    ),
            )
            .when_some(self.error.clone(), |el, error| {
                el.child(
                    div()
                        .id("export-error")
                        .role(gpui_kit::Role::Status)
                        .aria_label(error.clone())
                        .flex_none()
                        .max_h(px(54.))
                        .overflow_y_scroll()
                        .text_color(cx.theme().danger)
                        .child(PathText::new(&error))
                        .test_support(),
                )
            })
            .child(
                footer(cx)
                    .child(
                        div()
                            .flex_1()
                            .text_color(cx.theme().muted_foreground)
                            .child(status(
                                "export-estimate",
                                metrics(self.data.total(self.scope), count),
                            )),
                    )
                    .child(dismiss("export-dismiss", "export.cancel").outline())
                    .child(
                        action("export-start", "export.start")
                            .primary()
                            .disabled(count == 0)
                            .on_click(cx.listener(|this, _, window, cx| this.start(window, cx))),
                    ),
            )
            .into_any_element()
    }

    fn options_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let opt = self.options;
        let options = v_flex()
            .gap_2()
            .pt_1()
            .pl(px(OPTION_INDENT))
            .pb_1()
            .when(opt.format == FileFormat::Csv, |el| {
                el.child(
                    h_flex()
                        .child(label("export.separator").w(px(LABEL_WIDTH - OPTION_INDENT)))
                        .child(
                            ButtonGroup::new("export-delimiters").outline().children(
                                [
                                    (Delimiter::Comma, "export.comma", "export-comma"),
                                    (Delimiter::Tab, "export.tab", "export-tab"),
                                    (Delimiter::Semicolon, "export.semicolon", "export-semicolon"),
                                ]
                                .map(|(value, key, id)| {
                                    button(id)
                                        .label(tr(key))
                                        .selected(opt.delimiter == value)
                                        .when(opt.delimiter == value, |button| {
                                            button
                                                .bg(cx.theme().list_active)
                                                .text_color(cx.theme().link)
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.options.delimiter = value;
                                            cx.notify();
                                        }))
                                }),
                            ),
                        ),
                )
                .child(
                    h_flex()
                        .gap_5()
                        .child(
                            Checkbox::new("export-header")
                                .with_size(Size::XSmall)
                                .label(tr("export.header"))
                                .checked(opt.header)
                                .on_change(cx.listener(|this, value, _, cx| {
                                    this.options.header = *value;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Checkbox::new("export-bom")
                                .with_size(Size::XSmall)
                                .label(tr("export.bom"))
                                .checked(opt.bom)
                                .on_change(cx.listener(|this, value, _, cx| {
                                    this.options.bom = *value;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .when(opt.format == FileFormat::Json, |el| {
                el.child(
                    Checkbox::new("export-indent")
                        .with_size(Size::XSmall)
                        .label(tr("export.indent"))
                        .checked(opt.indent)
                        .on_change(cx.listener(|this, value, _, cx| {
                            this.options.indent = *value;
                            cx.notify();
                        })),
                )
            });
        Collapsible::new()
            .open(self.advanced)
            .child(
                h_flex().child(
                    button("export-advanced")
                        .ghost()
                        .pl_0()
                        .label(tr("export.advanced"))
                        .aria_expanded(self.advanced)
                        .child(
                            Icon::new(if self.advanced {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .size(px(12.)),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.advanced = !this.advanced;
                            cx.notify();
                        })),
                ),
            )
            .content(options)
    }

    fn field_picker(&self, height: f32, cx: &mut Context<Self>) -> AnyElement {
        let summary = self.field_summary(self.selected_count());
        let view = cx.entity().downgrade();
        // Keep the last visible checkbox clear of the footer, including at 640 × 420.
        let row_height = if height < 360. { 24. } else { 26. };
        let capacity = ((height - 110.) / row_height).floor().clamp(3., 12.) as usize;
        let list_height = self.fields.len().clamp(1, capacity) as f32 * row_height;
        let list = uniform_list(
            "export-columns",
            self.matching.len(),
            move |range, _, cx| {
                let Some(entity) = view.upgrade() else {
                    return Vec::new();
                };
                let this = entity.read(cx);
                range
                    .map(|row| {
                        let index = this.matching[row];
                        let field = &this.fields[index];
                        let handle = view.clone();
                        let name = field.name.clone();
                        let kind = field.kind.clone();
                        Checkbox::new(("export-field", index))
                            .with_size(Size::XSmall)
                            .w_full()
                            .h(px(row_height))
                            .px_1()
                            .when(this.matching.len() > capacity, |row| row.pr_3())
                            .py(px((row_height - 16.) / 2.))
                            .hover(|style| style.bg(cx.theme().list_hover))
                            .accessibility_label(name.clone())
                            .when(name.len() > 32 || kind.len() > 26, |el| {
                                el.tooltip(format!("{name}  ·  {kind}"))
                            })
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(div().flex_1().min_w_0().text_ellipsis().child(name))
                                    .child(
                                        div()
                                            .max_w(px(220.))
                                            .text_color(cx.theme().muted_foreground)
                                            .text_ellipsis()
                                            .child(kind),
                                    ),
                            )
                            .checked(this.selected[index])
                            .on_change(move |selected, _, cx| {
                                let _ = handle.update(cx, |this, cx| {
                                    this.selected[index] = *selected;
                                    cx.notify();
                                });
                            })
                    })
                    .collect::<Vec<_>>()
            },
        )
        .track_scroll(&self.field_scroll)
        .size_full();
        v_flex()
            .gap_2()
            .child(
                Input::new(&self.search)
                    .with_size(Size::Small)
                    .text_xs()
                    .focus_ring(false)
                    .id("export-search")
                    .accessibility_id("export-search")
                    .aria_label(tr("export.search"))
                    .cleanable(true),
            )
            .child(
                h_flex().gap_1().children(
                    [
                        ("export-all", "export.all", Some(true)),
                        ("export-none", "export.none", Some(false)),
                        ("export-invert", "export.invert", None),
                    ]
                    .map(|(id, key, choice)| {
                        button(id)
                            .ghost()
                            .disabled(self.matching.is_empty())
                            .label(tr(key))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                for &i in &this.matching {
                                    this.selected[i] = choice.unwrap_or(!this.selected[i]);
                                }
                                cx.notify();
                            }))
                    }),
                ),
            )
            .child(div().relative().w_full().h(px(list_height)).when_else(
                self.matching.is_empty(),
                |el| {
                    el.flex()
                        .items_center()
                        .justify_center()
                        .text_color(cx.theme().muted_foreground)
                        .child(tr("export.no_fields"))
                },
                |el| {
                    el.child(list)
                        .child(Scrollbar::vertical(&self.field_scroll))
                },
            ))
            .child(
                footer(cx)
                    .child(
                        div()
                            .flex_1()
                            .text_color(cx.theme().muted_foreground)
                            .child(status("export-picked", summary)),
                    )
                    .child(self.cancel_button("export-fields-cancel", cx))
                    .child(action("export-back", "export.back").primary().on_click(
                        cx.listener(|this, _, window, cx| this.return_to_form(window, cx)),
                    )),
            )
            .into_any_element()
    }

    fn cancel_button(&self, id: &'static str, cx: &Context<Self>) -> Button {
        action(id, "export.cancel")
            .outline()
            .on_click(cx.listener(|this, _, window, cx| {
                this.cancel(window, cx);
            }))
    }

    fn confirm(&self, path: &Path, cx: &mut Context<Self>) -> AnyElement {
        v_flex()
            .gap_2()
            .child(tr("export.exists"))
            .child(h_flex().child(path_text(path)))
            .child(
                footer(cx)
                    .child(self.cancel_button("export-return", cx))
                    .child(
                        action("export-replace", "export.replace")
                            .primary()
                            .on_click(cx.listener(|this, _, window, cx| this.start(window, cx))),
                    ),
            )
            .into_any_element()
    }

    fn progress(&self, cx: &mut Context<Self>) -> AnyElement {
        let Stage::Writing {
            path,
            start,
            progress,
            ..
        } = &self.stage
        else {
            unreachable!()
        };
        let rows = progress.rows.load(Relaxed);
        let total = self.data.total(self.scope).filter(|&n| n > 0);
        let bytes = human_size(progress.bytes.load(Relaxed));
        let percent = total.map(|n| (100. * rows as f32 / n as f32).min(99.));
        let stopped = progress.cancelled.load(Relaxed);
        let token = progress.clone();
        v_flex()
            .gap_2()
            .child(h_flex().child(path_text(path)))
            .child(
                Progress::new("export-progress")
                    .value(percent.unwrap_or_default())
                    .loading(percent.is_none()),
            )
            .child(
                h_flex()
                    .justify_between()
                    .child(if let Some(n) = total {
                        format!(
                            "{} / {}  ·  {:.0}%",
                            group_int(rows),
                            row_count_label(n),
                            percent.unwrap_or_default()
                        )
                    } else {
                        row_count_label(rows)
                    })
                    .child(format!("{bytes}  ·  {}", elapsed(start.elapsed()))),
            )
            .child(
                footer(cx).child(
                    button("export-stop")
                        .outline()
                        .label(tr(if stopped {
                            "export.stopping"
                        } else {
                            "export.stop"
                        }))
                        .disabled(stopped)
                        .on_click(cx.listener(move |_, _, _, cx| {
                            token.cancelled.store(true, Relaxed);
                            cx.notify();
                        })),
                ),
            )
            .into_any_element()
    }
}
