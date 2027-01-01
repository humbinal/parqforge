//! Width constraints and mouse tracking for the two optional side cards.

pub(super) const WORKBENCH_PADDING: f32 = 6.;
pub(super) const CARD_GAP: f32 = 6.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pane {
    Partitions,
    Inspector,
}

impl Pane {
    pub(super) fn handle_id(self) -> &'static str {
        match self {
            Self::Partitions => "partition-splitter",
            Self::Inspector => "inspector-splitter",
        }
    }

    fn minimum(self) -> f32 {
        match self {
            Self::Partitions => 154.,
            Self::Inspector => 164.,
        }
    }

    fn maximum(self) -> f32 {
        match self {
            Self::Partitions => 800.,
            Self::Inspector => 420.,
        }
    }
}

pub(super) struct PaneWidths {
    left: f32,
    right: f32,
}

impl Default for PaneWidths {
    fn default() -> Self {
        Self {
            left: 198.,
            right: 196.,
        }
    }
}

pub(super) struct PaneLayout {
    pub left: Option<f32>,
    pub right: Option<f32>,
    pub center: f32,
    available: f32,
}

impl PaneWidths {
    pub(super) fn layout(&self, width: f32, left: bool, right: bool) -> PaneLayout {
        let left_min = if left { Pane::Partitions.minimum() } else { 0. };
        let right_min = if right { Pane::Inspector.minimum() } else { 0. };
        let gutters = CARD_GAP * (u8::from(left) + u8::from(right)) as f32;
        let usable = width - 2. * WORKBENCH_PADDING - gutters;
        let minimum_center = (usable - left_min - right_min).clamp(270., 344.);
        let available = usable - minimum_center;
        let left_extra = if left { self.left - left_min } else { 0. };
        let right_extra = if right { self.right - right_min } else { 0. };
        let extra = left_extra + right_extra;
        let scale = if extra > 0. {
            ((available - left_min - right_min) / extra).clamp(0., 1.)
        } else {
            0.
        };
        let left = left.then_some(left_min + left_extra * scale);
        let right = right.then_some(right_min + right_extra * scale);
        PaneLayout {
            left,
            right,
            center: usable - left.unwrap_or_default() - right.unwrap_or_default(),
            available,
        }
    }

    pub(super) fn set(&mut self, pane: Pane, width: f32, layout: PaneLayout) {
        let other = match pane {
            Pane::Partitions => layout.right,
            Pane::Inspector => layout.left,
        };
        let max =
            (layout.available - other.unwrap_or_default()).clamp(pane.minimum(), pane.maximum());
        let width = width.clamp(pane.minimum(), max);
        match pane {
            Pane::Partitions => {
                self.left = width;
                if let Some(right) = other {
                    self.right = right;
                }
            }
            Pane::Inspector => {
                self.right = width;
                if let Some(left) = other {
                    self.left = left;
                }
            }
        }
    }

    pub(super) fn reset(&mut self, pane: Pane) {
        let defaults = Self::default();
        match pane {
            Pane::Partitions => self.left = defaults.left,
            Pane::Inspector => self.right = defaults.right,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Resize {
    pub(super) pane: Pane,
    pub(super) start_x: f32,
    pub(super) width: f32,
}

impl Resize {
    pub(super) fn width_at(self, x: f32) -> f32 {
        match self.pane {
            Pane::Partitions => self.width + (x - self.start_x),
            Pane::Inspector => self.width - (x - self.start_x),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_window_keeps_space_for_the_workbench() {
        let mut panes = PaneWidths::default();
        panes.set(Pane::Partitions, 1000., panes.layout(1600., true, true));
        let wide = panes.layout(1600., true, true);
        assert_eq!(wide.left, Some(800.));
        assert_eq!(wide.right, Some(196.));

        let mut regular_panes = PaneWidths::default();
        let regular = regular_panes.layout(1100., true, true);
        regular_panes.set(Pane::Partitions, 1000., regular);
        let regular = regular_panes.layout(1100., true, true);
        assert_eq!(regular.right, Some(196.));
        assert_eq!(
            1100.
                - 2. * (WORKBENCH_PADDING + CARD_GAP)
                - regular.left.unwrap()
                - regular.right.unwrap(),
            344.
        );

        let narrow = panes.layout(640., true, true);
        assert_eq!(narrow.left, Some(154.));
        assert_eq!(narrow.right, Some(164.));
        assert!(
            640. - 2. * (WORKBENCH_PADDING + CARD_GAP)
                - narrow.left.unwrap()
                - narrow.right.unwrap()
                >= 270.
        );
    }
}
