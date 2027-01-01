//! Status bar and metadata view. Metrics come from the active page and its table.
use super::{ParqForgeApp, appearance::Palette, table::GridSelection, tr};
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::{
    Icon, IconName, Sizable, Size, h_flex, label::Label, status_bar::StatusBar, tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{App, Context, FontWeight, SharedString, div, prelude::*, px};

/// 字节大小转人类可读（B / KB / MB / GB）。
pub(super) fn human_size(bytes: u64) -> String {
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

/// 千分位分组，便于阅读大数字。
pub(super) fn group_int(n: usize) -> String {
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

fn count_label(n: usize, singular: &str, plural: &str) -> String {
    if n == 1 {
        tr(singular)
    } else {
        rust_i18n::t!(plural, n => group_int(n)).to_string()
    }
}

pub(super) fn row_count_label(rows: usize) -> String {
    count_label(rows, "status.one_row", "status.rows")
}

pub(super) fn selected_rows_label(n: usize) -> String {
    count_label(n, "status.one_selected_row", "status.selected_rows")
}

pub(super) fn range_label(rows: usize, cols: usize) -> String {
    rust_i18n::t!("status.selected_range", rows => group_int(rows), cols => group_int(cols), cells => group_int(rows * cols)).to_string()
}

impl ParqForgeApp {
    fn render_file_metrics(&self, cx: &App) -> impl IntoElement {
        let data = self.data_table.read(cx).delegate();
        let total = self.active_file_info().map_or(0, |info| info.num_rows);
        let shown = data.row_count();
        let rows = if total > shown {
            let offset = (self.page - 1) * super::document::PAGE_ROWS;
            rust_i18n::t!(
                "status.rows_truncated",
                shown => format!("{}–{}",group_int(offset+1),group_int(offset+shown)),
                total => group_int(total)
            )
            .to_string()
        } else {
            row_count_label(shown)
        };
        let mut metrics = vec![
            rows,
            count_label(
                data.column_count().saturating_sub(1),
                "status.one_column",
                "status.columns",
            ),
        ];
        if let Some(info) = self.active_file_info() {
            metrics.push(count_label(
                info.num_row_groups,
                "status.one_row_group",
                "status.row_groups",
            ));
        }
        metrics.push(human_size(
            self.pages.as_ref().map_or(0, |pages| pages.size),
        ));
        let summary = metrics.join(" · ");
        h_flex()
            .id("status-file-metrics")
            .flex_1()
            .min_w_0()
            .flex_wrap()
            .justify_center()
            .gap_x_2()
            .children(
                metrics
                    .into_iter()
                    .map(|item| div().min_w_0().max_w_full().text_ellipsis().child(item)),
            )
            .tooltip(move |window, cx| Tooltip::new(summary.clone()).build(window, cx))
    }

    pub(super) fn render_statusbar(&self, width: f32, pal: Palette, cx: &App) -> impl IntoElement {
        let ready = self.load.ready();
        let selection = match self.active_selection(cx) {
            GridSelection::None => tr("status.no_selection"),
            GridSelection::Rows(n) => selected_rows_label(n),
            GridSelection::Range { rows, cols } => range_label(rows.len(), cols.len()),
            GridSelection::Cell(row, col) => format!(
                "{} · {}",
                rust_i18n::t!("inspector.row", n => row + 1),
                self.active_grid().read(cx).delegate().column_name(col)
            ),
        };
        StatusBar::new()
            .w_full()
            .flex_shrink_0()
            .bg(pal.sidebar)
            .border_color(pal.border)
            .left(
                h_flex()
                    .gap_1()
                    .child(Icon::new(gpui_kit::assets::IconName::Zap).size(px(13.)))
                    .child(if self.load.pending() {
                        tr("content.loading")
                    } else {
                        rust_i18n::t!("status.read_ms", ms => self.load.elapsed_ms).to_string()
                    }),
            )
            .left(
                h_flex()
                    .gap_1()
                    .text_color(pal.success)
                    .child(Icon::new(IconName::Check).size(px(13.)))
                    .child(tr("status.read_only")),
            )
            .when(ready, |bar| bar.child(self.render_file_metrics(cx)))
            .right(
                div()
                    .id("status-selection")
                    .role(gpui_kit::Role::Status)
                    .aria_label(selection.clone())
                    .max_w(px((width * 0.24).clamp(64., 260.)))
                    .text_ellipsis()
                    .child(selection.clone())
                    .tooltip(move |window, cx| Tooltip::new(selection.clone()).build(window, cx))
                    .test_support(),
            )
    }

    pub(super) fn render_metadata(&self, pal: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(pages) = self.pages.as_ref() else {
            return div()
                .p_4()
                .text_sm()
                .text_color(pal.muted_fg)
                .child(tr("metadata.unavailable"))
                .into_any_element();
        };
        let info = &pages.info;
        let all = self.nav.current == Some(super::document::Target::All);
        let partition = all
            || matches!(
                self.nav.current,
                Some(super::document::Target::Partition(_))
            );
        let partitions = if partition {
            info.partition_cols.join(", ")
        } else if let Some(file) = self.nav.catalog.files.first() {
            file.values
                .iter()
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            String::new()
        };
        let mut metrics = vec![
            (tr("metadata.rows"), group_int(info.num_rows)),
            (tr("metadata.columns"), group_int(info.columns.len())),
            (tr("metadata.row_groups"), group_int(info.num_row_groups)),
            (
                tr(if partition {
                    "metadata.total_size"
                } else {
                    "metadata.size"
                }),
                human_size(pages.size),
            ),
            (
                tr("metadata.partitions"),
                if partitions.is_empty() {
                    "-".into()
                } else {
                    partitions
                },
            ),
        ];
        if partition {
            metrics.insert(4, (tr("metadata.files"), group_int(info.num_files)));
        }
        let summary = metrics
            .iter()
            .map(|(label, value)| format!("{label}: {value}"))
            .collect::<Vec<_>>()
            .join("\n");
        let tile = |(label, value): (String, String)| {
            v_flex()
                .id(SharedString::from(label.clone()))
                .flex_1()
                .min_w_0()
                .gap_1()
                .p_3()
                .bg(pal.surface)
                .child(div().text_xs().text_color(pal.muted_fg).child(label))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(Label::new(value).selectable(true)),
                )
        };
        let bottom = metrics.split_off(3);

        div()
            .id("metadata-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_3()
            .child(
                pal.card()
                    .child(
                        h_flex()
                            .px_3()
                            .py_2()
                            .border_b_1()
                            .border_color(pal.border)
                            .child(
                                div()
                                    .flex_1()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(tr(if all {
                                        "metadata.dataset_title"
                                    } else if partition {
                                        "metadata.partition_title"
                                    } else {
                                        "metadata.title"
                                    })),
                            )
                            .child(
                                super::tool_button("copy-summary")
                                    .outline()
                                    .icon(IconName::Copy)
                                    .with_size(Size::Small)
                                    .label(tr("metadata.copy"))
                                    .on_click(cx.listener(move |_, _, window, cx| {
                                        super::notice::copy(
                                            summary.clone(),
                                            "metadata.copied",
                                            window,
                                            cx,
                                        );
                                    })),
                            ),
                    )
                    .child(
                        v_flex()
                            .gap(px(1.))
                            .bg(pal.border)
                            .child(
                                div()
                                    .flex()
                                    .gap(px(1.))
                                    .children(metrics.into_iter().map(tile)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(1.))
                                    .children(bottom.into_iter().map(tile)),
                            ),
                    ),
            )
            .into_any_element()
    }
}
