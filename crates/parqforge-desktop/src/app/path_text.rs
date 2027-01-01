//! Path display with hard breaks at the measured width, independent of word boundaries.

use std::ops::Range;

use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, SharedString, Style, TextStyle, Window,
    base::SelectableText, div, prelude::*, px, size,
};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone)]
pub(super) struct PathText {
    text: SharedString,
}

impl PathText {
    pub(super) fn new(text: &str) -> Self {
        Self {
            text: SharedString::new(text),
        }
    }

    fn lines(
        &self,
        width: Option<Pixels>,
        style: &TextStyle,
        window: &Window,
    ) -> Vec<Range<usize>> {
        let font_size = style.font_size.to_pixels(window.rem_size());
        let system = window.text_system();
        let measure = |range: Range<usize>| {
            let runs = &[style.to_run(range.len())];
            system
                .layout_line(SharedString::new(&self.text[range]), font_size, runs, None)
                .width
        };
        let mut result = Vec::new();
        let mut start = 0;
        for paragraph in self.text.split('\n') {
            let end = start + paragraph.len();
            if let Some(width) = width
                && start < end
                && measure(start..end) > width
            {
                let boundaries: Vec<_> = paragraph
                    .grapheme_indices(true)
                    .map(|(index, grapheme)| start + index + grapheme.len())
                    .collect();
                let mut next = 0;
                let mut line_start = start;
                while next < boundaries.len() {
                    // Always consume one grapheme, even if the window is narrower than it.
                    let count = boundaries[next..]
                        .partition_point(|&end| measure(line_start..end) <= width)
                        .max(1);
                    next += count;
                    let line_end = boundaries[next - 1];
                    result.push(line_start..line_end);
                    line_start = line_end;
                }
            } else {
                result.push(start..end);
            }
            start = end + 1;
        }
        result
    }
}

impl Element for PathText {
    type RequestLayoutState = TextStyle;
    type PrepaintState = AnyElement;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, TextStyle) {
        let path = self.clone();
        let style = window.text_style();
        let text_style = style.clone();
        let line_height = style.line_height_in_pixels(window.rem_size());
        let layout =
            window.request_measured_layout(Style::default(), move |known, available, window, _| {
                let width = known.width.or(match available.width {
                    AvailableSpace::Definite(width) => Some(width),
                    AvailableSpace::MinContent => Some(px(0.)),
                    AvailableSpace::MaxContent => None,
                });
                size(
                    width.unwrap_or_default(),
                    line_height * path.lines(width, &text_style, window).len() as f32,
                )
            });
        (layout, style)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        style: &mut TextStyle,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let mut text = String::with_capacity(self.text.len());
        for (index, range) in self
            .lines(Some(bounds.size.width), style, window)
            .into_iter()
            .enumerate()
        {
            if index > 0 {
                text.push('\n');
            }
            text.push_str(&self.text[range]);
        }
        let label = SelectableText::new("path-text", text).in_paint_order();
        let mut label = div()
            .w(bounds.size.width)
            .whitespace_nowrap()
            .child(label)
            .into_any_element();
        label.prepaint_as_root(
            bounds.origin,
            size(
                AvailableSpace::Definite(bounds.size.width),
                AvailableSpace::MaxContent,
            ),
            window,
            cx,
        );
        label
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut TextStyle,
        label: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        label.paint(window, cx);
    }
}
