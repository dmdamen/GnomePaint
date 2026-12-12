//! Which pixels a line, brush tip, shape or flood fill covers.

use std::collections::VecDeque;

use crate::image::Image;

pub type Point = (i32, i32);

/// The pixels from `from` to `to`, both included (Bresenham).
pub fn line(from: Point, to: Point) -> Vec<Point> {
    let (dx, dy) = ((to.0 - from.0).abs(), -(to.1 - from.1).abs());
    let (sx, sy) = ((to.0 - from.0).signum(), (to.1 - from.1).signum());
    let (mut x, mut y, mut err) = (from.0, from.1, dx + dy);
    // A line has exactly one pixel per step along its longer axis; counting
    // them (rather than looping until `to`) means a slip can never run away.
    let steps = dx.max(-dy);
    let mut points = Vec::with_capacity(steps as usize + 1);
    points.push((x, y));
    for _ in 0..steps {
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
        points.push((x, y));
    }
    points
}

/// Offsets of a round brush tip `width` pixels across.
pub fn tip(width: u32) -> Vec<Point> {
    let w = width.max(1) as i32;
    let centre = f64::from(w - 1) / 2.0;
    let radius2 = (f64::from(w) / 2.0).powi(2);
    let mut points = Vec::new();
    for j in 0..w {
        for i in 0..w {
            let (fx, fy) = (f64::from(i) - centre, f64::from(j) - centre);
            if fx * fx + fy * fy <= radius2 {
                points.push((i - (w - 1) / 2, j - (w - 1) / 2));
            }
        }
    }
    points
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Rectangle,
    Ellipse,
}

/// The pixels of `shape` drawn in the box spanned by corners `a` and `b`,
/// split into the outline (`width` thick) and what lies inside it.
pub fn shape(shape: Shape, a: Point, b: Point, width: u32) -> (Vec<Point>, Vec<Point>) {
    let (x0, x1, y0, y1) = (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1));
    let inset = width.max(1) as i32;
    let (mut outline, mut inside) = (Vec::new(), Vec::new());
    for y in y0..=y1 {
        for x in x0..=x1 {
            if contains(shape, (x0, y0, x1, y1), inset, x, y) {
                inside.push((x, y));
            } else if contains(shape, (x0, y0, x1, y1), 0, x, y) {
                outline.push((x, y));
            }
        }
    }
    (outline, inside)
}

/// Whether pixel (x, y) lies in the shape filling the box, shrunk by `inset`.
fn contains(shape: Shape, (x0, y0, x1, y1): (i32, i32, i32, i32), inset: i32, x: i32, y: i32) -> bool {
    let rx = f64::from(x1 - x0 + 1) / 2.0 - f64::from(inset);
    let ry = f64::from(y1 - y0 + 1) / 2.0 - f64::from(inset);
    if rx <= 0.0 || ry <= 0.0 {
        return false;
    }
    let dx = f64::from(x) + 0.5 - (f64::from(x0) + f64::from(x1 + 1)) / 2.0;
    let dy = f64::from(y) + 0.5 - (f64::from(y0) + f64::from(y1 + 1)) / 2.0;
    match shape {
        // Whole pixels: at least `inset` away from every edge of the box.
        Shape::Rectangle => x - x0 >= inset && x1 - x >= inset && y - y0 >= inset && y1 - y >= inset,
        Shape::Ellipse => (dx / rx).powi(2) + (dy / ry).powi(2) <= 1.0,
    }
}

/// The pixels connected to `start` (up, down, left, right) whose colour
/// differs from the start pixel's by at most `tolerance` percent.
pub fn flood(image: &Image, start: Point, tolerance: u8) -> Vec<Point> {
    let Some(target) = image.get(start.0, start.1) else {
        return Vec::new();
    };
    let limit = u32::from(tolerance.min(100)) * 255;
    let mut seen = vec![false; image.pixels().len()];
    let mut queue = VecDeque::from([start]);
    let mut points = Vec::new();
    while let Some((x, y)) = queue.pop_front() {
        let Some(i) = image.index(x, y) else { continue };
        if seen[i] || u32::from(image.pixels()[i].distance(target)) * 100 > limit {
            continue;
        }
        seen[i] = true;
        points.push((x, y));
        queue.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Rgba;

    #[test]
    fn line_includes_both_ends() {
        assert_eq!(line((0, 0), (0, 0)), vec![(0, 0)]);
        assert_eq!(line((0, 0), (3, 0)), vec![(0, 0), (1, 0), (2, 0), (3, 0)]);
        assert_eq!(line((0, 2), (0, 0)), vec![(0, 2), (0, 1), (0, 0)]);
        assert_eq!(line((0, 0), (2, 2)), vec![(0, 0), (1, 1), (2, 2)]);
        assert_eq!(line((4, 0), (0, 2)), vec![(4, 0), (3, 1), (2, 1), (1, 2), (0, 2)]);
        assert_eq!(line((0, 0), (1, 3)), vec![(0, 0), (0, 1), (1, 2), (1, 3)]);
        assert_eq!(line((2, 3), (5, 4)), vec![(2, 3), (3, 3), (4, 4), (5, 4)]);
        assert_eq!(line((3, 5), (4, 2)), vec![(3, 5), (3, 4), (4, 3), (4, 2)]);
    }

    #[test]
    fn tips_are_round() {
        assert_eq!(tip(0), vec![(0, 0)]);
        assert_eq!(tip(1), vec![(0, 0)]);
        assert_eq!(tip(2), vec![(0, 0), (1, 0), (0, 1), (1, 1)]);
        assert_eq!(tip(3).len(), 9);
        let four = tip(4);
        assert_eq!(four.len(), 12);
        assert!(!four.contains(&(-1, -1)));
        assert!(four.contains(&(0, -1)) && four.contains(&(2, 1)) && !four.contains(&(2, 2)));
        // Only the four corners fall outside the circle, not the pixels next to them.
        assert_eq!(tip(6).len(), 32);
    }

    fn sorted(mut v: Vec<Point>) -> Vec<Point> {
        v.sort();
        v
    }

    #[test]
    fn rectangle_outline_and_inside() {
        let (outline, inside) = shape(Shape::Rectangle, (3, 3), (0, 0), 1);
        assert_eq!(outline.len(), 12);
        assert_eq!(sorted(inside), vec![(1, 1), (1, 2), (2, 1), (2, 2)]);
        let (outline, inside) = shape(Shape::Rectangle, (0, 0), (4, 2), 1);
        assert_eq!(outline.len(), 12);
        assert_eq!(inside, vec![(1, 1), (2, 1), (3, 1)]);
    }

    #[test]
    fn thick_outline_eats_the_inside() {
        let (outline, inside) = shape(Shape::Rectangle, (0, 0), (3, 3), 2);
        assert_eq!((outline.len(), inside.len()), (16, 0));
        let (outline, inside) = shape(Shape::Rectangle, (0, 0), (5, 5), 2);
        assert_eq!((outline.len(), inside.len()), (32, 4));
    }

    #[test]
    fn shape_thinner_than_its_outline_is_all_outline() {
        let column = vec![(0, 0), (0, 1), (0, 2), (0, 3), (0, 4)];
        assert_eq!(shape(Shape::Ellipse, (0, 0), (0, 4), 1), (column, vec![]));
        let row = vec![(0, 0), (1, 0), (2, 0), (3, 0), (4, 0)];
        assert_eq!(shape(Shape::Ellipse, (0, 0), (4, 0), 1), (row, vec![]));
    }

    #[test]
    fn shapes_are_the_same_wherever_they_are_drawn() {
        for kind in [Shape::Ellipse, Shape::Rectangle] {
            let moved = |v: Vec<Point>| sorted(v.into_iter().map(|(x, y)| (x - 10, y - 20)).collect());
            let (outline, inside) = shape(kind, (10, 20), (16, 25), 1);
            let (o, i) = shape(kind, (0, 0), (6, 5), 1);
            assert_eq!((moved(outline), moved(inside)), (sorted(o), sorted(i)));
        }
    }

    #[test]
    fn single_pixel_shape_is_outline() {
        assert_eq!(shape(Shape::Ellipse, (2, 2), (2, 2), 1), (vec![(2, 2)], vec![]));
        assert_eq!(shape(Shape::Rectangle, (2, 2), (2, 2), 0), (vec![(2, 2)], vec![]));
    }

    #[test]
    fn ellipse_leaves_the_corners_out() {
        let (outline, inside) = shape(Shape::Ellipse, (0, 0), (6, 6), 1);
        let all: Vec<_> = outline.iter().chain(&inside).collect();
        assert!(!all.contains(&&(0, 0)) && !all.contains(&&(6, 6)) && !all.contains(&&(0, 6)));
        assert!(outline.contains(&(3, 0)) && outline.contains(&(0, 3)) && outline.contains(&(6, 3)));
        assert!(inside.contains(&(3, 3)) && !outline.contains(&(3, 3)));
        assert_eq!(all.len(), 37);
        assert_eq!(inside.len(), 21);
    }

    #[test]
    fn ellipse_in_a_wide_box() {
        let (outline, inside) = shape(Shape::Ellipse, (0, 0), (8, 2), 1);
        assert!(outline.contains(&(0, 1)) && outline.contains(&(8, 1)) && outline.contains(&(4, 0)));
        assert!(!outline.contains(&(0, 0)));
        assert_eq!(inside, (1..=7).map(|x| (x, 1)).collect::<Vec<_>>());
    }

    fn board() -> Image {
        // . . X .
        // . . X .
        // X X X .
        let mut img = Image::new(4, 3, Rgba::WHITE);
        for (x, y) in [(2, 0), (2, 1), (0, 2), (1, 2), (2, 2)] {
            img.set(x, y, Rgba::new(0, 0, 0, 255));
        }
        img
    }

    #[test]
    fn flood_stops_at_other_colours() {
        let img = board();
        assert_eq!(sorted(flood(&img, (0, 0), 0)), vec![(0, 0), (0, 1), (1, 0), (1, 1)]);
        assert_eq!(flood(&img, (3, 0), 0).len(), 3);
        assert_eq!(flood(&img, (9, 9), 0), vec![]);
    }

    #[test]
    fn flood_tolerance_is_a_percentage() {
        let mut img = Image::new(3, 1, Rgba::WHITE);
        img.set(1, 0, Rgba::new(255, 255, 204, 255)); // 51 off = 20%
        img.set(2, 0, Rgba::new(255, 255, 203, 255)); // 52 off
        assert_eq!(flood(&img, (0, 0), 19).len(), 1);
        assert_eq!(flood(&img, (0, 0), 20).len(), 2);
        assert_eq!(flood(&img, (0, 0), 100).len(), 3);
        assert_eq!(flood(&img, (0, 0), 200).len(), 3);
    }
}
