//! A picture: a stack of layers with undo history.

use crate::color::Rgba;
use crate::image::Image;

/// How many steps can be undone.
pub const HISTORY_LIMIT: usize = 30;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub name: String,
    pub image: Image,
    pub visible: bool,
    pub opacity: u8,
}

impl Layer {
    fn new(name: String, image: Image) -> Layer {
        Layer { name, image, visible: true, opacity: 255 }
    }
}

/// The document's state as an undo step saw it.
#[derive(Clone, Debug)]
struct Snapshot {
    layers: Vec<Layer>,
    active: usize,
    revision: u64,
}

/// Layers are kept bottom first. There is always at least one.
#[derive(Debug)]
pub struct Document {
    layers: Vec<Layer>,
    active: usize,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// Identifies the current state; every change gets a new one.
    revision: u64,
    last_revision: u64,
    saved_revision: u64,
    /// The layer whose opacity was the last change, so dragging a slider is
    /// one undo step.
    adjusting_opacity: Option<usize>,
}

impl Document {
    /// A blank white picture.
    pub fn new(width: u32, height: u32) -> Document {
        Document::from_image(Image::new(width, height, Rgba::WHITE))
    }

    /// A picture opened from a file, with the image as its only layer.
    pub fn from_image(image: Image) -> Document {
        Document {
            layers: vec![Layer::new("Background".into(), image)],
            active: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            revision: 0,
            last_revision: 0,
            saved_revision: 0,
            adjusting_opacity: None,
        }
    }

    pub fn width(&self) -> u32 {
        self.layers[0].image.width()
    }

    pub fn height(&self) -> u32 {
        self.layers[0].image.height()
    }

    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    pub fn active(&self) -> usize {
        self.active
    }

    /// Chooses the layer the tools paint on (not an undo step).
    pub fn set_active(&mut self, index: usize) {
        if index < self.layers.len() {
            self.active = index;
        }
    }

    pub fn active_image(&self) -> &Image {
        &self.layers[self.active].image
    }

    /// For the tools: call [`Document::checkpoint`] before changing it.
    pub(crate) fn active_image_mut(&mut self) -> &mut Image {
        &mut self.layers[self.active].image
    }

    /// What the picture looks like: the visible layers on top of each other.
    pub fn composite(&self) -> Image {
        let mut out = Image::new(self.width(), self.height(), Rgba::TRANSPARENT);
        for layer in self.layers.iter().filter(|l| l.visible) {
            blend_onto(&mut out, layer);
        }
        out
    }

    // History ---------------------------------------------------------------

    /// Records the current state as an undo step, before a change.
    pub(crate) fn checkpoint(&mut self) {
        self.undo.push(self.snapshot());
        if self.undo.len() > HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.adjusting_opacity = None;
        self.last_revision += 1;
        self.revision = self.last_revision;
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { layers: self.layers.clone(), active: self.active, revision: self.revision }
    }

    fn restore(&mut self, s: Snapshot) {
        self.layers = s.layers;
        self.active = s.active;
        self.revision = s.revision;
        self.adjusting_opacity = None;
    }

    #[cfg(test)]
    pub(crate) fn undo_steps(&self) -> usize {
        self.undo.len()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            self.redo.push(self.snapshot());
            self.restore(s);
        }
    }

    pub fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            self.undo.push(self.snapshot());
            self.restore(s);
        }
    }

    /// Whether there are changes since the last save (or since opening).
    pub fn is_dirty(&self) -> bool {
        self.revision != self.saved_revision
    }

    pub fn mark_saved(&mut self) {
        self.saved_revision = self.revision;
    }

    // Layers -----------------------------------------------------------------

    /// Adds a transparent layer above the active one and makes it active.
    pub fn add_layer(&mut self) {
        self.checkpoint();
        let name = format!("Layer {}", self.layers.len() + 1);
        let image = Image::new(self.width(), self.height(), Rgba::TRANSPARENT);
        self.active += 1;
        self.layers.insert(self.active, Layer::new(name, image));
    }

    /// Deletes the active layer, unless it is the only one.
    pub fn delete_layer(&mut self) {
        if self.layers.len() > 1 {
            self.checkpoint();
            self.layers.remove(self.active);
            self.active = self.active.saturating_sub(1);
        }
    }

    pub fn duplicate_layer(&mut self) {
        self.checkpoint();
        let mut copy = self.layers[self.active].clone();
        copy.name = format!("{} copy", copy.name);
        self.active += 1;
        self.layers.insert(self.active, copy);
    }

    pub fn move_layer_up(&mut self) {
        if self.active + 1 < self.layers.len() {
            self.checkpoint();
            self.layers.swap(self.active, self.active + 1);
            self.active += 1;
        }
    }

    pub fn move_layer_down(&mut self) {
        if self.active > 0 {
            self.checkpoint();
            self.layers.swap(self.active, self.active - 1);
            self.active -= 1;
        }
    }

    /// Paints the active layer onto the one below it and removes it.
    pub fn merge_layer_down(&mut self) {
        if self.active > 0 {
            self.checkpoint();
            let top = self.layers.remove(self.active);
            self.active -= 1;
            if top.visible {
                blend_onto(&mut self.layers[self.active].image, &top);
            }
        }
    }

    /// Merges every visible layer into one; hidden layers are dropped.
    pub fn flatten(&mut self) {
        if self.layers.len() > 1 {
            self.checkpoint();
            let image = self.composite();
            self.layers = vec![Layer::new("Background".into(), image)];
            self.active = 0;
        }
    }

    pub fn set_layer_visible(&mut self, index: usize, visible: bool) {
        if self.layers.get(index).is_some_and(|l| l.visible != visible) {
            self.checkpoint();
            self.layers[index].visible = visible;
        }
    }

    /// Repeated calls for the same layer make one undo step.
    pub fn set_layer_opacity(&mut self, index: usize, opacity: u8) {
        if self.layers.get(index).is_none_or(|l| l.opacity == opacity) {
            return;
        }
        if self.adjusting_opacity != Some(index) {
            self.checkpoint();
            self.adjusting_opacity = Some(index);
        }
        self.layers[index].opacity = opacity;
    }

    // Image and adjustments ----------------------------------------------------

    /// Applies `f` to every layer as one undo step (flips and rotations).
    pub fn transform(&mut self, f: fn(&mut Image)) {
        self.checkpoint();
        for layer in &mut self.layers {
            f(&mut layer.image);
        }
    }

    /// Applies `f` to every pixel of the active layer as one undo step.
    pub fn adjust(&mut self, f: fn(Rgba) -> Rgba) {
        self.checkpoint();
        self.active_image_mut().map(f);
    }
}

fn blend_onto(below: &mut Image, layer: &Layer) {
    for (d, s) in below.pixels_mut().iter_mut().zip(layer.image.pixels()) {
        *d = s.with_opacity(layer.opacity).over(*d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgba = Rgba::new(255, 0, 0, 255);

    fn names(doc: &Document) -> Vec<&str> {
        doc.layers().iter().map(|l| l.name.as_str()).collect()
    }

    #[test]
    fn new_document_is_one_white_clean_layer() {
        let doc = Document::new(4, 3);
        assert_eq!((doc.width(), doc.height()), (4, 3));
        assert_eq!(names(&doc), ["Background"]);
        assert_eq!(doc.composite(), Image::new(4, 3, Rgba::WHITE));
        assert!(!doc.is_dirty() && !doc.can_undo() && !doc.can_redo());
        assert_eq!(doc.active(), 0);
    }

    #[test]
    fn composite_stacks_visible_layers_with_opacity() {
        let mut doc = Document::new(1, 1);
        doc.add_layer();
        doc.layers[1].image.set(0, 0, RED);
        assert_eq!(doc.composite().get(0, 0), Some(RED));
        doc.set_layer_opacity(1, 128);
        assert_eq!(doc.composite().get(0, 0), Some(Rgba::new(255, 127, 127, 255)));
        doc.set_layer_visible(1, false);
        assert_eq!(doc.composite().get(0, 0), Some(Rgba::WHITE));
        doc.set_layer_visible(0, false);
        assert_eq!(doc.composite().get(0, 0), Some(Rgba::TRANSPARENT));
    }

    #[test]
    fn add_inserts_above_the_active_layer() {
        let mut doc = Document::new(2, 2);
        doc.add_layer();
        doc.add_layer();
        assert_eq!(names(&doc), ["Background", "Layer 2", "Layer 3"]);
        doc.set_active(1);
        doc.add_layer();
        assert_eq!(names(&doc), ["Background", "Layer 2", "Layer 4", "Layer 3"]);
        assert_eq!(doc.active(), 2);
        assert_eq!(doc.active_image(), &Image::new(2, 2, Rgba::TRANSPARENT));
        assert!(doc.is_dirty());
    }

    #[test]
    fn set_active_ignores_missing_layers() {
        let mut doc = Document::new(1, 1);
        doc.add_layer();
        doc.set_active(0);
        doc.set_active(2);
        assert_eq!(doc.active(), 0);
        doc.set_active(1);
        assert_eq!(doc.active(), 1);
    }

    #[test]
    fn delete_keeps_the_last_layer() {
        let mut doc = Document::new(1, 1);
        doc.delete_layer();
        assert_eq!(doc.layers().len(), 1);
        assert!(!doc.can_undo());
        doc.add_layer();
        doc.add_layer();
        doc.set_active(1);
        doc.delete_layer();
        assert_eq!(names(&doc), ["Background", "Layer 3"]);
        assert_eq!(doc.active(), 0);
        doc.delete_layer();
        assert_eq!(names(&doc), ["Layer 3"]);
        assert_eq!(doc.active(), 0);
    }

    #[test]
    fn duplicate_copies_the_active_layer() {
        let mut doc = Document::new(1, 1);
        doc.add_layer();
        doc.add_layer();
        doc.set_active(0);
        doc.duplicate_layer();
        assert_eq!(names(&doc), ["Background", "Background copy", "Layer 2", "Layer 3"]);
        assert_eq!(doc.active(), 1);
        assert_eq!(doc.active_image(), &Image::new(1, 1, Rgba::WHITE));
    }

    #[test]
    fn move_up_and_down_stop_at_the_ends() {
        let mut doc = Document::new(1, 1);
        doc.add_layer();
        doc.move_layer_up();
        assert!(!doc.can_redo());
        let steps = doc.undo.len();
        doc.move_layer_up();
        assert_eq!(doc.undo.len(), steps);
        doc.move_layer_down();
        assert_eq!(names(&doc), ["Layer 2", "Background"]);
        assert_eq!(doc.active(), 0);
        doc.move_layer_down();
        assert_eq!(doc.undo.len(), steps + 1);
        doc.move_layer_up();
        assert_eq!(names(&doc), ["Background", "Layer 2"]);
        assert_eq!(doc.active(), 1);
    }

    #[test]
    fn merge_down_blends_into_the_layer_below() {
        let mut doc = Document::new(1, 1);
        doc.merge_layer_down();
        assert!(!doc.can_undo());
        doc.add_layer();
        doc.active_image_mut().set(0, 0, RED);
        doc.set_layer_opacity(1, 128);
        doc.merge_layer_down();
        assert_eq!(names(&doc), ["Background"]);
        assert_eq!(doc.active(), 0);
        assert_eq!(doc.active_image().get(0, 0), Some(Rgba::new(255, 127, 127, 255)));
    }

    #[test]
    fn merging_a_hidden_layer_drops_it() {
        let mut doc = Document::new(1, 1);
        doc.add_layer();
        doc.active_image_mut().set(0, 0, RED);
        doc.set_layer_visible(1, false);
        doc.merge_layer_down();
        assert_eq!(doc.layers().len(), 1);
        assert_eq!(doc.active_image().get(0, 0), Some(Rgba::WHITE));
    }

    #[test]
    fn flatten_merges_what_is_visible() {
        let mut doc = Document::new(1, 1);
        doc.flatten();
        assert!(!doc.can_undo());
        doc.add_layer();
        doc.active_image_mut().set(0, 0, RED);
        doc.add_layer();
        doc.flatten();
        assert_eq!(names(&doc), ["Background"]);
        assert_eq!(doc.active(), 0);
        assert_eq!(doc.composite().get(0, 0), Some(RED));
    }

    #[test]
    fn visibility_change_is_an_undo_step_only_when_it_changes() {
        let mut doc = Document::new(1, 1);
        doc.set_layer_visible(0, true);
        doc.set_layer_visible(5, false);
        assert!(!doc.can_undo());
        doc.set_layer_visible(0, false);
        assert!(!doc.layers()[0].visible && doc.can_undo());
        doc.undo();
        assert!(doc.layers()[0].visible);
    }

    #[test]
    fn dragging_opacity_is_one_undo_step() {
        let mut doc = Document::new(1, 1);
        doc.set_layer_opacity(0, 255);
        doc.set_layer_opacity(3, 10);
        assert!(!doc.can_undo());
        doc.add_layer();
        doc.set_layer_opacity(0, 200);
        doc.set_layer_opacity(0, 100);
        doc.set_layer_opacity(1, 50);
        doc.set_layer_opacity(1, 40);
        assert_eq!(doc.undo.len(), 3);
        doc.undo();
        assert_eq!((doc.layers()[0].opacity, doc.layers()[1].opacity), (100, 255));
        doc.set_layer_opacity(0, 90);
        doc.undo();
        assert_eq!(doc.layers()[0].opacity, 100);
        doc.set_layer_opacity(0, 80);
        doc.add_layer();
        doc.set_layer_opacity(0, 70);
        doc.undo();
        assert_eq!(doc.layers()[0].opacity, 80);
    }

    #[test]
    fn undo_and_redo_walk_the_history() {
        let mut doc = Document::new(2, 1);
        doc.undo();
        doc.redo();
        doc.add_layer();
        doc.add_layer();
        doc.undo();
        assert_eq!(doc.layers().len(), 2);
        assert_eq!(doc.active(), 1);
        assert!(doc.can_redo());
        doc.undo();
        assert_eq!(doc.layers().len(), 1);
        assert_eq!(doc.active(), 0);
        assert!(!doc.can_undo() && !doc.is_dirty());
        doc.redo();
        doc.redo();
        assert_eq!(doc.layers().len(), 3);
        assert!(!doc.can_redo());
        doc.undo();
        doc.add_layer();
        assert!(!doc.can_redo());
    }

    #[test]
    fn history_is_limited() {
        let mut doc = Document::new(1, 1);
        for _ in 0..HISTORY_LIMIT + 5 {
            doc.add_layer();
        }
        for _ in 0..HISTORY_LIMIT + 5 {
            doc.undo();
        }
        assert_eq!(doc.layers().len(), 6);
    }

    #[test]
    fn dirty_follows_the_saved_state() {
        let mut doc = Document::new(1, 1);
        doc.add_layer();
        doc.mark_saved();
        assert!(!doc.is_dirty());
        doc.undo();
        assert!(doc.is_dirty());
        doc.redo();
        assert!(!doc.is_dirty());
        doc.undo();
        doc.add_layer();
        assert!(doc.is_dirty(), "a different change is not the saved state");
    }

    #[test]
    fn transform_applies_to_every_layer() {
        let mut doc = Document::new(3, 2);
        doc.add_layer();
        doc.transform(Image::rotate_clockwise);
        assert!(doc.layers().iter().all(|l| (l.image.width(), l.image.height()) == (2, 3)));
        assert_eq!((doc.width(), doc.height()), (2, 3));
        doc.undo();
        assert_eq!((doc.width(), doc.height()), (3, 2));
    }

    #[test]
    fn adjust_changes_only_the_active_layer() {
        let mut doc = Document::new(1, 1);
        doc.add_layer();
        doc.set_active(0);
        doc.adjust(Rgba::inverted);
        assert_eq!(doc.layers()[0].image.get(0, 0), Some(Rgba::BLACK));
        assert_eq!(doc.layers()[1].image.get(0, 0), Some(Rgba::TRANSPARENT));
        doc.undo();
        assert_eq!(doc.layers()[0].image.get(0, 0), Some(Rgba::WHITE));
    }
}
