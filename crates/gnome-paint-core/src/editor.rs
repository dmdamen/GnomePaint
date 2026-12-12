//! The painting tools: what a press, drag and release on the canvas does.

use crate::color::Rgba;
use crate::document::Document;
use crate::image::Image;
use crate::raster::{self, Point, Shape};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Pencil,
    Brush,
    Eraser,
    Line,
    Rectangle,
    Ellipse,
    Fill,
    Picker,
}

impl Tool {
    pub const ALL: [Tool; 8] =
        [Tool::Pencil, Tool::Brush, Tool::Eraser, Tool::Line, Tool::Rectangle, Tool::Ellipse, Tool::Fill, Tool::Picker];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Pencil => "Pencil",
            Tool::Brush => "Paintbrush",
            Tool::Eraser => "Eraser",
            Tool::Line => "Line",
            Tool::Rectangle => "Rectangle",
            Tool::Ellipse => "Ellipse",
            Tool::Fill => "Paint Bucket",
            Tool::Picker => "Color Picker",
        }
    }
}

/// How rectangles and ellipses are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeStyle {
    /// The outline in the drawing colour.
    Outline,
    /// Filled with the drawing colour.
    Filled,
    /// The outline in the drawing colour, filled with the other one.
    OutlineAndFill,
}

/// How a tool changes the pixels it touches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ink {
    /// Paint over what was there.
    Blend(Rgba),
    /// Replace what was there.
    Replace(Rgba),
}

/// A drag in progress.
struct Stroke {
    /// The active layer as it was when the drag began.
    base: Image,
    /// Pixels already painted, so a stroke never paints one twice.
    painted: Vec<bool>,
    start: Point,
    last: Point,
    color: Rgba,
    other: Rgba,
}

pub struct Editor {
    pub doc: Document,
    pub tool: Tool,
    pub primary: Rgba,
    pub secondary: Rgba,
    /// Brush and outline width in pixels.
    pub width: u32,
    pub shape_style: ShapeStyle,
    /// Paint bucket tolerance, in percent.
    pub tolerance: u8,
    stroke: Option<Stroke>,
}

impl Editor {
    pub fn new(doc: Document) -> Editor {
        Editor {
            doc,
            tool: Tool::Brush,
            primary: Rgba::BLACK,
            secondary: Rgba::WHITE,
            width: 2,
            shape_style: ShapeStyle::Outline,
            tolerance: 50,
            stroke: None,
        }
    }

    pub fn swap_colors(&mut self) {
        std::mem::swap(&mut self.primary, &mut self.secondary);
    }

    /// A button press at image pixel `p`. The secondary (right) button
    /// paints with the secondary colour.
    pub fn press(&mut self, p: Point, secondary: bool) {
        let (color, other) = if secondary { (self.secondary, self.primary) } else { (self.primary, self.secondary) };
        match self.tool {
            Tool::Picker => {
                if let Some(c) = self.doc.active_image().get(p.0, p.1) {
                    *(if secondary { &mut self.secondary } else { &mut self.primary }) = c;
                }
            }
            Tool::Fill => {
                let points = raster::flood(self.doc.active_image(), p, self.tolerance);
                if !points.is_empty() {
                    self.doc.checkpoint();
                    let image = self.doc.active_image_mut();
                    for (x, y) in points {
                        let i = image.index(x, y).expect("flood stays inside");
                        image.pixels_mut()[i] = color.over(image.pixels()[i]);
                    }
                }
            }
            _ => {
                self.doc.checkpoint();
                let base = self.doc.active_image().clone();
                let painted = vec![false; base.pixels().len()];
                self.stroke = Some(Stroke { base, painted, start: p, last: p, color, other });
                self.draw(p);
            }
        }
    }

    /// The pointer moved to `p` with the button held.
    pub fn drag(&mut self, p: Point) {
        if self.stroke.is_some() {
            self.draw(p);
        }
    }

    pub fn release(&mut self) {
        self.stroke = None;
    }

    fn draw(&mut self, p: Point) {
        let Some(mut stroke) = self.stroke.take() else { return };
        let ink = Ink::Blend(stroke.color);
        match self.tool {
            Tool::Pencil => {
                let color = stroke.color;
                self.paint_line(&mut stroke, p, 1, Ink::Replace(color));
            }
            Tool::Brush => self.paint_line(&mut stroke, p, self.width, ink),
            Tool::Eraser => self.paint_line(&mut stroke, p, self.width, Ink::Replace(Rgba::TRANSPARENT)),
            _ => {
                // Shapes are drawn afresh from the start point on every move.
                *self.doc.active_image_mut() = stroke.base.clone();
                stroke.painted.fill(false);
                match self.tool {
                    Tool::Line => {
                        stroke.last = stroke.start;
                        self.paint_line(&mut stroke, p, self.width, ink);
                    }
                    Tool::Rectangle => self.paint_shape(&mut stroke, Shape::Rectangle, p),
                    _ => self.paint_shape(&mut stroke, Shape::Ellipse, p),
                }
            }
        }
        stroke.last = p;
        self.stroke = Some(stroke);
    }

    fn paint_line(&mut self, stroke: &mut Stroke, to: Point, width: u32, ink: Ink) {
        let tip = raster::tip(width);
        for (x, y) in raster::line(stroke.last, to) {
            self.plot(stroke, tip.iter().map(|(dx, dy)| (x + dx, y + dy)), ink);
        }
    }

    fn paint_shape(&mut self, stroke: &mut Stroke, shape: Shape, to: Point) {
        let (outline, inside) = raster::shape(shape, stroke.start, to, self.width);
        let (color, other) = (Ink::Blend(stroke.color), Ink::Blend(stroke.other));
        match self.shape_style {
            ShapeStyle::Outline => self.plot(stroke, outline, color),
            ShapeStyle::Filled => self.plot(stroke, outline.into_iter().chain(inside), color),
            ShapeStyle::OutlineAndFill => {
                self.plot(stroke, outline, color);
                self.plot(stroke, inside, other);
            }
        }
    }

    fn plot(&mut self, stroke: &mut Stroke, points: impl IntoIterator<Item = Point>, ink: Ink) {
        let image = self.doc.active_image_mut();
        for (x, y) in points {
            let Some(i) = image.index(x, y) else { continue };
            if stroke.painted[i] {
                continue;
            }
            stroke.painted[i] = true;
            image.pixels_mut()[i] = match ink {
                Ink::Blend(c) => c.over(stroke.base.pixels()[i]),
                Ink::Replace(c) => c,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgba = Rgba::new(255, 0, 0, 255);
    const HALF_RED: Rgba = Rgba::new(255, 0, 0, 128);
    const BLUE: Rgba = Rgba::new(0, 0, 255, 255);

    fn editor(tool: Tool) -> Editor {
        let mut e = Editor::new(Document::new(8, 8));
        e.tool = tool;
        e.primary = RED;
        e.secondary = BLUE;
        e.width = 1;
        e
    }

    fn at(e: &Editor, x: i32, y: i32) -> Rgba {
        e.doc.active_image().get(x, y).unwrap()
    }

    fn count(e: &Editor, c: Rgba) -> usize {
        e.doc.active_image().pixels().iter().filter(|p| **p == c).count()
    }

    #[test]
    fn defaults() {
        let e = Editor::new(Document::new(1, 1));
        assert_eq!((e.tool, e.primary, e.secondary), (Tool::Brush, Rgba::BLACK, Rgba::WHITE));
        assert_eq!((e.width, e.shape_style, e.tolerance), (2, ShapeStyle::Outline, 50));
    }

    #[test]
    fn tool_names() {
        let names: Vec<_> = Tool::ALL.iter().map(|t| t.name()).collect();
        assert_eq!(
            names,
            ["Pencil", "Paintbrush", "Eraser", "Line", "Rectangle", "Ellipse", "Paint Bucket", "Color Picker"]
        );
    }

    #[test]
    fn swap_colors() {
        let mut e = editor(Tool::Brush);
        e.swap_colors();
        assert_eq!((e.primary, e.secondary), (BLUE, RED));
    }

    #[test]
    fn brush_draws_a_connected_stroke_as_one_undo_step() {
        let mut e = editor(Tool::Brush);
        e.press((1, 1), false);
        e.drag((5, 1));
        e.drag((5, 4));
        e.release();
        assert_eq!(count(&e, RED), 8);
        assert_eq!(at(&e, 3, 1), RED);
        assert_eq!(at(&e, 5, 3), RED);
        e.doc.undo();
        assert_eq!(count(&e, RED), 0);
        assert!(!e.doc.can_undo());
    }

    #[test]
    fn brush_width_and_secondary_button() {
        let mut e = editor(Tool::Brush);
        e.width = 3;
        e.press((4, 4), true);
        assert_eq!(count(&e, BLUE), 9);
    }

    #[test]
    fn translucent_brush_does_not_build_up_within_a_stroke() {
        let mut e = editor(Tool::Brush);
        e.primary = HALF_RED;
        e.width = 3;
        e.press((3, 3), false);
        e.drag((4, 3));
        e.drag((3, 3));
        let mixed = HALF_RED.over(Rgba::WHITE);
        assert_eq!(at(&e, 3, 3), mixed);
        assert_eq!(count(&e, mixed), 12);
        e.release();
        e.press((3, 3), false);
        assert_eq!(at(&e, 3, 3), HALF_RED.over(mixed));
    }

    #[test]
    fn pencil_is_one_pixel_and_replaces() {
        let mut e = editor(Tool::Pencil);
        e.primary = HALF_RED;
        e.width = 5;
        e.press((2, 2), false);
        e.drag((2, 3));
        assert_eq!(count(&e, HALF_RED), 2);
    }

    #[test]
    fn eraser_makes_pixels_transparent() {
        let mut e = editor(Tool::Eraser);
        e.width = 2;
        e.press((0, 0), false);
        assert_eq!(count(&e, Rgba::TRANSPARENT), 4);
    }

    #[test]
    fn drag_without_press_does_nothing() {
        let mut e = editor(Tool::Brush);
        e.drag((1, 1));
        e.release();
        e.drag((2, 2));
        assert_eq!(count(&e, RED), 0);
        assert!(!e.doc.can_undo());
    }

    #[test]
    fn painting_off_the_canvas_is_clipped() {
        let mut e = editor(Tool::Brush);
        e.press((-3, 2), false);
        e.drag((2, 2));
        assert_eq!(count(&e, RED), 3);
    }

    #[test]
    fn line_follows_the_pointer_from_the_start() {
        let mut e = editor(Tool::Line);
        e.press((0, 0), false);
        e.drag((7, 0));
        e.drag((7, 7));
        e.release();
        assert_eq!(count(&e, RED), 8);
        assert_eq!((at(&e, 4, 4), at(&e, 7, 7)), (RED, RED));
        assert_eq!((at(&e, 4, 0), at(&e, 0, 7)), (Rgba::WHITE, Rgba::WHITE));
        assert_eq!(e.doc.undo_steps(), 1);
    }

    #[test]
    fn rectangle_outline_is_redrawn_while_dragging() {
        let mut e = editor(Tool::Rectangle);
        e.press((1, 1), false);
        e.drag((6, 6));
        e.drag((3, 3));
        assert_eq!(count(&e, RED), 8);
        assert_eq!(at(&e, 2, 2), Rgba::WHITE);
    }

    #[test]
    fn rectangle_keeps_its_corners() {
        let mut e = editor(Tool::Rectangle);
        e.press((1, 1), false);
        e.drag((6, 6));
        assert_eq!(count(&e, RED), 20);
        assert_eq!((at(&e, 1, 1), at(&e, 6, 6)), (RED, RED));
    }

    #[test]
    fn dragging_after_release_paints_nothing() {
        let mut e = editor(Tool::Brush);
        e.press((0, 0), false);
        e.release();
        e.drag((5, 0));
        assert_eq!(count(&e, RED), 1);
    }

    #[test]
    fn filled_shapes() {
        let mut e = editor(Tool::Rectangle);
        e.shape_style = ShapeStyle::Filled;
        e.press((1, 1), false);
        e.drag((3, 3));
        assert_eq!(count(&e, RED), 9);
        let mut e = editor(Tool::Rectangle);
        e.shape_style = ShapeStyle::OutlineAndFill;
        e.press((1, 1), true);
        e.drag((3, 3));
        assert_eq!((count(&e, BLUE), count(&e, RED)), (8, 1));
    }

    #[test]
    fn ellipse_leaves_corners() {
        let mut e = editor(Tool::Ellipse);
        e.shape_style = ShapeStyle::Filled;
        e.press((0, 0), false);
        e.drag((6, 6));
        assert_eq!(count(&e, RED), 37);
        assert_eq!(at(&e, 0, 0), Rgba::WHITE);
    }

    #[test]
    fn fill_paints_the_connected_area() {
        let mut e = editor(Tool::Pencil);
        e.press((0, 3), false);
        e.drag((7, 3));
        e.release();
        e.tool = Tool::Fill;
        e.primary = BLUE;
        e.press((0, 0), false);
        e.release();
        assert_eq!(count(&e, BLUE), 24);
        assert_eq!(e.doc.undo_steps(), 2);
        e.press((9, 9), false);
        assert_eq!(e.doc.undo_steps(), 2);
    }

    #[test]
    fn fill_blends_and_respects_tolerance() {
        let mut e = editor(Tool::Fill);
        e.doc.active_image_mut().set(0, 0, Rgba::new(250, 250, 250, 255));
        e.tolerance = 0;
        e.primary = HALF_RED;
        e.press((1, 1), false);
        assert_eq!(count(&e, HALF_RED.over(Rgba::WHITE)), 63);
    }

    #[test]
    fn picker_takes_the_colour_without_an_undo_step() {
        let mut e = editor(Tool::Pencil);
        e.press((2, 2), false);
        e.release();
        e.tool = Tool::Picker;
        e.primary = BLUE;
        e.press((2, 2), false);
        assert_eq!(e.primary, RED);
        e.press((0, 0), true);
        assert_eq!(e.secondary, Rgba::WHITE);
        e.press((20, 0), true);
        assert_eq!(e.secondary, Rgba::WHITE);
        e.drag((0, 0));
        assert_eq!(e.doc.undo_steps(), 1);
    }

    #[test]
    fn tools_paint_on_the_active_layer() {
        let mut e = editor(Tool::Brush);
        e.doc.add_layer();
        e.press((0, 0), false);
        assert_eq!(e.doc.layers()[1].image.get(0, 0), Some(RED));
        assert_eq!(e.doc.layers()[0].image.get(0, 0), Some(Rgba::WHITE));
    }
}
