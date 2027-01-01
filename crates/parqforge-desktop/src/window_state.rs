//! Fit restored and cascaded windows to a visible work area.

use gpui_kit::{App, Bounds, DisplayId, Pixels, Window, WindowBounds, point, px, size};

use crate::config::{Settings, WindowPlacement};

pub(crate) fn initial_bounds(
    saved: Option<WindowPlacement>,
    cx: &App,
) -> (WindowBounds, Option<DisplayId>) {
    let default = Bounds::centered(None, size(px(1100.), px(720.)), cx);
    let (desired, maximized) = saved
        .and_then(|placement| saved_bounds(placement).map(|bounds| (bounds, placement.maximized)))
        .unwrap_or((default, false));
    let best = cx
        .displays()
        .into_iter()
        .filter_map(|display| {
            let overlap = desired.intersect(&display.visible_bounds()).size;
            let area = f32::from(overlap.width.max(px(0.))) * f32::from(overlap.height.max(px(0.)));
            (area > 0.).then_some((display, area))
        })
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(display, _)| display)
        .or_else(|| cx.primary_display());
    let bounds = best.as_ref().map_or(desired, |display| {
        fit_to_display(desired, display.visible_bounds())
    });
    let state = if maximized {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    };
    (state, best.map(|display| display.id()))
}

fn saved_bounds(saved: WindowPlacement) -> Option<Bounds<Pixels>> {
    ([saved.x, saved.y, saved.width, saved.height]
        .into_iter()
        .all(f32::is_finite)
        && saved.width > 0.
        && saved.height > 0.)
        .then(|| {
            Bounds::new(
                point(px(saved.x), px(saved.y)),
                size(px(saved.width), px(saved.height)),
            )
        })
}

pub(crate) fn minimum_size() -> gpui_kit::Size<Pixels> {
    size(px(640.), px(420.))
}

fn fit_to_display(bounds: Bounds<Pixels>, area: Bounds<Pixels>) -> Bounds<Pixels> {
    let minimum = minimum_size();
    let size = size(
        bounds.size.width.max(minimum.width).min(area.size.width),
        bounds.size.height.max(minimum.height).min(area.size.height),
    );
    if !area.intersects(&bounds) {
        return Bounds::centered_at(area.center(), size);
    }
    Bounds::new(
        point(
            bounds
                .origin
                .x
                .clamp(area.left(), area.right() - size.width),
            bounds
                .origin
                .y
                .clamp(area.top(), area.bottom() - size.height),
        ),
        size,
    )
}

pub(crate) fn placement(window: &Window, cx: &App) -> Option<WindowPlacement> {
    // Windows can report a move to off-screen coordinates before its minimize
    // notification reaches GPUI. Keep the last visible bounds in that interval.
    if !window.is_visible()
        || (cfg!(target_os = "windows")
            && cx.primary_display().is_some()
            && !cx
                .displays()
                .iter()
                .any(|display| window.bounds().intersects(&display.bounds())))
    {
        return None;
    }
    let saved = from_bounds(window.window_bounds());
    saved_bounds(saved).map(|_| saved)
}

pub(crate) fn save(placement: WindowPlacement, cx: &mut App) {
    let settings = cx.global_mut::<Settings>();
    settings.window = Some(placement);
    settings.save();
}

pub(crate) fn cascaded_bounds(
    placement: WindowPlacement,
    window: &Window,
    cx: &App,
) -> (WindowBounds, Option<DisplayId>) {
    let Some(display) = window.display(cx) else {
        return initial_bounds(
            Some(WindowPlacement {
                maximized: false,
                ..placement
            }),
            cx,
        );
    };
    let area = display.visible_bounds();
    let mut bounds = fit_to_display(saved_bounds(placement).unwrap_or(area), area);
    // Wrap each axis when the next offset would hit the work-area edge.
    let offset = px(28.);
    bounds.origin.x = if bounds.right() + offset <= area.right() {
        bounds.origin.x + offset
    } else {
        area.left()
    };
    bounds.origin.y = if bounds.bottom() + offset <= area.bottom() {
        bounds.origin.y + offset
    } else {
        area.top()
    };
    (WindowBounds::Windowed(bounds), Some(display.id()))
}

pub(crate) fn from_bounds(state: WindowBounds) -> WindowPlacement {
    let bounds = state.get_bounds();
    WindowPlacement {
        x: bounds.origin.x.into(),
        y: bounds.origin.y.into(),
        width: bounds.size.width.into(),
        height: bounds.size.height.into(),
        maximized: matches!(state, WindowBounds::Maximized(_)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
    }

    #[test]
    fn preserves_bounds_on_a_secondary_display_with_negative_coordinates() {
        let area = bounds(-1920., 0., 1920., 1040.);
        let saved = bounds(-1700., 80., 1000., 720.);
        assert_eq!(fit_to_display(saved, area), saved);
    }

    #[test]
    fn centers_a_window_from_a_disconnected_display() {
        let area = bounds(0., 0., 1280., 800.);
        assert_eq!(
            fit_to_display(bounds(-2200., 50., 900., 600.), area),
            bounds(190., 100., 900., 600.),
        );
    }

    #[test]
    fn moves_and_resizes_a_window_to_fit_a_smaller_work_area() {
        let area = bounds(0., 40., 800., 560.);
        assert_eq!(fit_to_display(bounds(650., 0., 1100., 720.), area), area);
    }
}
