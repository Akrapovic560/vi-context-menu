//! A list shows a few buttons at a time: which lines are on screen.

/// Buttons and submenu buttons shown at once (section titles do not count).
pub const VISIBLE: usize = 6;

/// `buttons[i]` tells whether line `i` can be selected (a section title cannot).
pub struct View {
    buttons: Vec<bool>,
}

impl View {
    pub fn new(buttons: impl IntoIterator<Item = bool>) -> Self {
        Self { buttons: buttons.into_iter().collect() }
    }

    fn lines(&self) -> Vec<usize> {
        (0..self.buttons.len()).filter(|&i| self.buttons[i]).collect()
    }

    /// Furthest the list can be scrolled, in buttons.
    pub fn max(&self) -> usize {
        self.lines().len().saturating_sub(VISIBLE)
    }

    /// Lines shown when `offset` buttons are above: a section title stays with its first button.
    pub fn range(&self, offset: usize) -> std::ops::Range<usize> {
        let lines = self.lines();
        if lines.is_empty() {
            return 0..self.buttons.len();
        }
        let offset = offset.min(self.max());
        let first = lines[offset];
        let start = if first > 0 && !self.buttons[first - 1] { first - 1 } else { first };
        start..lines[(offset + VISIBLE).min(lines.len()) - 1] + 1
    }

    /// Height in lines, the same wherever the list is scrolled so the menu does not jump.
    pub fn rows(&self) -> usize {
        (0..=self.max()).map(|o| self.range(o).len()).max().unwrap_or(0)
    }

    /// Offset for a point of the scroll bar, 0 at its top and 1 at its bottom.
    pub fn at(&self, fraction: f32) -> usize {
        ((fraction.max(0.0) * (self.max() + 1) as f32) as usize).min(self.max())
    }

    pub fn scroll(&self, offset: usize, notches: i32) -> usize {
        (offset as i32 + notches).clamp(0, self.max() as i32) as usize
    }

    /// (top, height) of the thumb, as fractions of the bar.
    pub fn thumb(&self, offset: usize) -> (f32, f32) {
        let total = self.max() + VISIBLE;
        (offset.min(self.max()) as f32 / total as f32, VISIBLE as f32 / total as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_button_can_be_reached_six_at_a_time() {
        // Two sections, as in the menu of a vehicle.
        let lines: Vec<bool> = [false, true, true, true, false, true, true, true, true, true, true, true].into();
        let view = View::new(lines.clone());
        let mut seen = vec![false; lines.len()];
        for offset in 0..=view.max() {
            let range = view.range(offset);
            assert_eq!(range.clone().filter(|&i| lines[i]).count(), VISIBLE);
            assert!(range.len() <= view.rows());
            range.for_each(|i| seen[i] = true);
        }
        assert!(seen.iter().all(|&s| s));
        assert_eq!(view.range(0).start, 0);
        assert_eq!(view.range(view.max()).end, lines.len());
    }

    #[test]
    fn short_lists_do_not_scroll() {
        let view = View::new([true, true, true]);
        assert_eq!((view.max(), view.rows(), view.range(9)), (0, 3, 0..3));
        assert_eq!(view.scroll(0, 5), 0);
    }

    #[test]
    fn wheel_and_bar_stay_inside() {
        let view = View::new([true; 10]);
        assert_eq!(view.scroll(0, -3), 0);
        assert_eq!(view.scroll(3, 9), 4);
        assert_eq!((view.at(-1.0), view.at(0.5), view.at(2.0)), (0, 2, 4));
        let (top, size) = view.thumb(view.max());
        assert!((top + size - 1.0).abs() < 1e-6);
    }
}
