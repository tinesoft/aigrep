//! Mouse hit-testing, ported from aikill: like the prototype's `reg(x, y, w, h, fn)`, every
//! clickable region is registered while drawing and the list is rebuilt each frame. The
//! "callback" is data (a [`Click`]) that the `App` applies.

use super::canvas::Rect32;
use crate::app::Click;

#[derive(Debug, Default)]
pub struct HitRegistry {
    regions: Vec<(Rect32, Click)>,
}

impl HitRegistry {
    pub fn clear(&mut self) {
        self.regions.clear();
    }

    pub fn reg(&mut self, x: i32, y: i32, w: i32, h: i32, click: Click) {
        self.regions.push((Rect32::new(x, y, w, h), click));
    }

    /// The last region registered under the cell wins (it was drawn on top).
    pub fn hit(&self, x: i32, y: i32) -> Option<Click> {
        self.regions
            .iter()
            .rev()
            .find(|(r, _)| r.contains(x, y))
            .map(|(_, c)| c.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_region_registered_wins() {
        let mut h = HitRegistry::default();
        h.reg(0, 0, 10, 10, Click::Row(1));
        h.reg(2, 2, 3, 3, Click::Row(2));
        assert_eq!(h.hit(3, 3), Some(Click::Row(2)));
        assert_eq!(h.hit(9, 9), Some(Click::Row(1)));
        assert_eq!(h.hit(10, 0), None);
        h.clear();
        assert_eq!(h.hit(0, 0), None);
    }
}
