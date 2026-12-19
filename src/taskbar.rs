//! Taskbar geometry in logical points (AppKit points, Windows DIPs). Work
//! areas can have negative origins.
pub const WIDTH: f64 = 64.0;
pub const ROW: f64 = 51.0;
pub const GRIP: f64 = 23.0;
pub const FOOT: f64 = 52.0;
const MARGIN: f64 = 12.0;

/// The height a bar needs to list `rows` applications, grip and Desk
/// button included.
pub fn stack_height(rows: usize) -> f64 {
    GRIP + FOOT + ROW * rows as f64
}

/// Which of the five tile tints an installed application gets. It depends
/// only on the application's key, so the tile keeps its colour across
/// launches and on every platform.
pub fn tint(key: &str) -> usize {
    usize::from(
        key.bytes()
            .fold(0u8, |n, b| n.wrapping_mul(31).wrapping_add(b))
            % 5,
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Frame {
    pub fn dock(self, previous: Option<Frame>, rows: usize) -> Frame {
        let width = WIDTH.min(self.width);
        let gap = MARGIN.min((self.width - width) / 2.);
        let height = stack_height(rows).min((self.height - 2. * MARGIN).max(0.));
        let right = previous.is_none_or(|old| old.x + old.width / 2. >= self.x + self.width / 2.);
        let x = if right {
            self.x + self.width - gap - width
        } else {
            self.x + gap
        };
        let bottom = self.y + MARGIN;
        let top = (self.y + self.height - MARGIN - height).max(bottom);
        let center = previous.map_or(self.y + self.height / 2., |old| old.y + old.height / 2.);
        Frame {
            x,
            y: (center - height / 2.).round().clamp(bottom, top),
            width,
            height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCREEN: Frame = Frame {
        x: -1440.,
        y: -100.,
        width: 1440.,
        height: 900.,
    };

    #[test]
    fn centers_on_the_right_and_snaps_inside_the_nearer_edge() {
        let bar = SCREEN.dock(None, 4);
        assert_eq!(bar.x, -76.);
        assert!((bar.y + bar.height / 2. - 350.).abs() <= 0.5);
        let dragged = Frame {
            x: -1140.,
            y: -400.,
            ..bar
        };
        let left = SCREEN.dock(Some(dragged), 4);
        assert_eq!((left.x, left.y), (-1428., -88.));
        let right = SCREEN.dock(
            Some(Frame {
                x: 10.,
                y: 900.,
                ..bar
            }),
            4,
        );
        assert_eq!((right.x, right.y + right.height), (-76., 788.));
    }

    #[test]
    fn folded_and_overflowing_bars_stay_within_the_work_area() {
        let full = SCREEN.dock(None, 400);
        assert_eq!(full.height, 876.);
        let folded = SCREEN.dock(Some(full), 0);
        assert_eq!(folded.height, GRIP + FOOT);
        assert_eq!(SCREEN.dock(Some(folded), 400), full);
    }

    #[test]
    fn stack_height_covers_grip_footer_and_every_row() {
        assert_eq!(stack_height(0), GRIP + FOOT);
        assert_eq!(stack_height(3), GRIP + FOOT + 3. * ROW);
    }

    #[test]
    fn tint_is_stable_and_spans_the_five_tile_colours() {
        assert_eq!(tint("web.browser.dweb"), tint("web.browser.dweb"));
        let seen: std::collections::BTreeSet<usize> =
            (0..12).map(|n| tint(&format!("app-{n}"))).collect();
        assert_eq!(seen.len(), 5);
        assert!(["", "a", "夹"].iter().all(|key| tint(key) < 5));
    }
}
