//! Workbench frame and the shared menu actions.
use gpui_kit::component::{TitleBar, h_flex, v_flex};
use gpui_kit::{
    Context, CursorStyle, ExternalPaths, FontWeight, MouseButton, Window, div, img, prelude::*, px,
};

use super::panes::{CARD_GAP, Pane, Resize, WORKBENCH_PADDING};
use super::{
    CloseFind, CloseSource, CloseWindow, Find, OpenFile, OpenFolder, OpenSettings, ParqForgeApp,
    SettingsTab, ShowAbout,
    appearance::{Palette, TITLE_BAR_HEIGHT},
};

impl Render for ParqForgeApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = Palette::from_app(cx);
        let root = div()
            .id("workbench")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .track_focus(&self.focus)
            .key_context("ParqForge");
        #[cfg(feature = "gui-profiler")]
        let root = root.on_action(|_: &super::CycleFrameOverlay, window, _| {
            window.cycle_debug_frame_overlay_mode()
        });
        root.bg(pal.bg)
            .text_color(pal.fg)
            .on_mouse_move(
                cx.listener(|this, event: &gpui_kit::MouseMoveEvent, window, cx| {
                    let Some(drag) = this.resize else { return };
                    if event.pressed_button != Some(MouseButton::Left) {
                        this.resize = None;
                    } else {
                        let limits = this.pane_layout(window);
                        this.panes.set(
                            drag.pane,
                            drag.width_at(f32::from(event.position.x)),
                            limits,
                        );
                    }
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.resize.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            // AppMenuBar restores the old focus on dismissal. Wait until it
            // finishes before focusing the search field or a dialog.
            .when(self.preview_ready(), |el| {
                el.on_action(cx.listener(|_, _: &super::ExportData, window, cx| {
                    cx.on_next_frame(window, Self::open_export)
                }))
                .on_action(
                    cx.listener(|_, _: &Find, window, cx| {
                        cx.on_next_frame(window, Self::open_find)
                    }),
                )
            })
            .on_action(cx.listener(|_, _: &OpenSettings, window, cx| {
                cx.on_next_frame(window, |this, window, cx| {
                    this.open_settings(SettingsTab::General, window, cx)
                })
            }))
            .on_action(cx.listener(|_, _: &ShowAbout, window, cx| {
                cx.on_next_frame(window, |this, window, cx| {
                    this.open_settings(SettingsTab::About, window, cx)
                })
            }))
            .on_action(cx.listener(|this, _: &CloseFind, window, cx| this.close_find(window, cx)))
            .on_action(cx.listener(|this, _: &OpenFile, window, cx| {
                this.open_dialog(true, false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenFolder, window, cx| {
                this.open_dialog(false, true, window, cx)
            }))
            .on_action(|_: &CloseWindow, window, cx| crate::windows::close(window, cx))
            .when(self.source().is_some(), |el| {
                el.on_action(cx.listener(|_, _: &CloseSource, window, cx| {
                    cx.on_next_frame(window, Self::close_source)
                }))
            })
            .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(pal.accent))
            .on_drop::<ExternalPaths>(cx.listener(|_, paths: &ExternalPaths, window, cx| {
                if let Some(path) = paths.paths().first() {
                    crate::windows::open_from(window, path, cx);
                }
            }))
            .child(self.render_titlebar(pal))
            .child(self.render_body(pal, window, cx))
    }
}

impl ParqForgeApp {
    fn render_titlebar(&self, pal: Palette) -> impl IntoElement {
        TitleBar::new()
            .on_close_window(|_, window, cx| crate::windows::close(window, cx))
            .h(px(TITLE_BAR_HEIGHT))
            .bg(pal.title_bar)
            .border_color(pal.border)
            .child(
                h_flex()
                    .h_full()
                    .gap_4()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(img(self.logo.clone()).size(px(22.)))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("ParqForge"),
                            ),
                    )
                    .child(div().w(px(182.)).h_full().child(self.menu_bar.clone())),
            )
    }

    pub(super) fn pane_layout(&self, window: &Window) -> super::panes::PaneLayout {
        self.panes.layout(
            f32::from(window.viewport_size().width),
            !self.nav.tree.is_empty() && !self.sidebar_hidden,
            self.source().is_some() && self.inspector_open,
        )
    }

    fn render_body(
        &self,
        pal: Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let layout = self.pane_layout(window);
        let opened = self.source().is_some();
        let grid = self.data_table.read(cx);
        if grid.delegate().needs_pin_update(grid, layout.center) {
            self.data_table.update(cx, |table, cx| {
                super::StringTable::sync_pin(table, layout.center, cx)
            });
        }

        div()
            .flex()
            .flex_row()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .p(px(WORKBENCH_PADDING))
            .when_some(layout.left, |body, width| {
                body.child(self.render_sidebar(width, pal, cx))
                    .child(self.splitter(Pane::Partitions, width, pal, cx))
            })
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .gap(px(CARD_GAP))
                    .when(opened, |workspace| {
                        workspace.child(self.render_file_header(pal, cx))
                    })
                    .child(
                        pal.card()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .when(opened, |card| {
                                card.child(self.render_workspace_header(pal, cx))
                            })
                            .child(self.render_content(pal, cx))
                            .when(opened, |card| {
                                card.child(self.render_statusbar(layout.center, pal, cx))
                            }),
                    ),
            )
            .when_some(layout.right, |body, width| {
                body.child(self.splitter(Pane::Inspector, width, pal, cx))
                    .child(self.render_inspector(width, pal, cx))
            })
    }

    fn splitter(
        &self,
        pane: Pane,
        width: f32,
        pal: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.resize.is_some_and(|drag| drag.pane == pane);
        div()
            .id(pane.handle_id())
            .w(px(CARD_GAP))
            .h_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .cursor(CursorStyle::ResizeLeftRight)
            .hover(|style| style.bg(pal.muted))
            .child(div().w(px(2.)).h(px(26.)).rounded_full().bg(if active {
                pal.link
            } else {
                pal.border
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui_kit::MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        this.panes.reset(pane);
                        this.resize = None;
                    } else {
                        this.resize = Some(Resize {
                            pane,
                            width,
                            start_x: f32::from(event.position.x),
                        });
                    }
                    cx.notify();
                }),
            )
    }
}
