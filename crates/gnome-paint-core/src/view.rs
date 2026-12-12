//! Zoom, and where the picture sits on the canvas widget.

/// The zoom steps, as factors (1.0 = one screen pixel per image pixel).
pub const ZOOM_LEVELS: [f64; 15] = [0.125, 0.25, 0.5, 0.75, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0, 24.0, 32.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub zoom: f64,
}

impl Default for View {
    fn default() -> View {
        View { zoom: 1.0 }
    }
}

impl View {
    pub fn zoom_in(&mut self) {
        if let Some(z) = ZOOM_LEVELS.iter().find(|z| **z > self.zoom) {
            self.zoom = *z;
        }
    }

    pub fn zoom_out(&mut self) {
        if let Some(z) = ZOOM_LEVELS.iter().rev().find(|z| **z < self.zoom) {
            self.zoom = *z;
        }
    }

    /// The size of the zoomed picture in widget pixels.
    pub fn content_size(&self, image: (u32, u32)) -> (i32, i32) {
        let scaled = |n: u32| (f64::from(n) * self.zoom).ceil() as i32;
        (scaled(image.0), scaled(image.1))
    }

    /// The picture's top-left corner in a widget of size `widget`: centred
    /// when it fits, at the edge when it does not.
    pub fn origin(&self, widget: (i32, i32), image: (u32, u32)) -> (f64, f64) {
        let (w, h) = self.content_size(image);
        (f64::from((widget.0 - w).max(0) / 2), f64::from((widget.1 - h).max(0) / 2))
    }

    /// The image pixel under widget point `p`; may lie outside the image.
    pub fn to_image(&self, widget: (i32, i32), image: (u32, u32), p: (f64, f64)) -> (i32, i32) {
        let (ox, oy) = self.origin(widget, image);
        (((p.0 - ox) / self.zoom).floor() as i32, ((p.1 - oy) / self.zoom).floor() as i32)
    }

    /// For the status bar: "800 × 600 · 100%".
    pub fn status(&self, image: (u32, u32)) -> String {
        format!("{} × {} · {}%", image.0, image.1, (self.zoom * 100.0).round())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_steps_through_the_levels_and_stops_at_the_ends() {
        let mut v = View::default();
        v.zoom_in();
        assert_eq!(v.zoom, 1.5);
        v.zoom_out();
        v.zoom_out();
        assert_eq!(v.zoom, 0.75);
        v.zoom = 32.0;
        v.zoom_in();
        assert_eq!(v.zoom, 32.0);
        v.zoom = 0.125;
        v.zoom_out();
        assert_eq!(v.zoom, 0.125);
        v.zoom = 1.2;
        v.zoom_in();
        assert_eq!(v.zoom, 1.5);
        v.zoom = 1.2;
        v.zoom_out();
        assert_eq!(v.zoom, 1.0);
    }

    #[test]
    fn content_size_rounds_up() {
        let v = View { zoom: 0.5 };
        assert_eq!(v.content_size((5, 4)), (3, 2));
        assert_eq!(View { zoom: 3.0 }.content_size((5, 4)), (15, 12));
    }

    #[test]
    fn small_pictures_are_centred() {
        let v = View { zoom: 2.0 };
        assert_eq!(v.origin((100, 50), (10, 10)), (40.0, 15.0));
        assert_eq!(v.origin((10, 10), (10, 10)), (0.0, 0.0));
    }

    #[test]
    fn widget_points_map_to_pixels() {
        let v = View { zoom: 2.0 };
        assert_eq!(v.to_image((100, 50), (10, 10), (40.0, 15.0)), (0, 0));
        assert_eq!(v.to_image((100, 50), (10, 10), (41.9, 18.5)), (0, 1));
        assert_eq!(v.to_image((100, 50), (10, 10), (39.0, 14.0)), (-1, -1));
        assert_eq!(v.to_image((100, 50), (10, 10), (50.0, 25.0)), (5, 5));
        assert_eq!(v.to_image((20, 20), (10, 10), (19.0, 3.0)), (9, 1));
    }

    #[test]
    fn status_line() {
        assert_eq!(View { zoom: 1.5 }.status((800, 600)), "800 × 600 · 150%");
        assert_eq!(View { zoom: 0.125 }.status((1, 2)), "1 × 2 · 13%");
    }
}
