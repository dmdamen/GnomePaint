//! A rectangle of pixels.

use crate::color::Rgba;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    width: u32,
    height: u32,
    pixels: Vec<Rgba>,
}

impl Image {
    /// An image filled with one colour. Sizes are at least 1×1.
    pub fn new(width: u32, height: u32, fill: Rgba) -> Image {
        let (width, height) = (width.max(1), height.max(1));
        Image { width, height, pixels: vec![fill; width as usize * height as usize] }
    }

    /// From tightly packed RGBA bytes; `None` if the length does not match.
    pub fn from_rgba8(width: u32, height: u32, bytes: &[u8]) -> Option<Image> {
        if width == 0 || height == 0 || bytes.len() != width as usize * height as usize * 4 {
            return None;
        }
        let pixels = bytes.as_chunks::<4>().0.iter().map(|&[r, g, b, a]| Rgba::new(r, g, b, a)).collect();
        Some(Image { width, height, pixels })
    }

    pub fn to_rgba8(&self) -> Vec<u8> {
        self.pixels.iter().flat_map(|p| [p.r, p.g, p.b, p.a]).collect()
    }

    /// The pixels in Cairo's ARGB32 format, rows of `4 * width` bytes.
    pub fn to_cairo_argb(&self) -> Vec<u8> {
        self.pixels.iter().flat_map(|p| p.premultiplied_argb().to_ne_bytes()).collect()
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn pixels(&self) -> &[Rgba] {
        &self.pixels
    }

    pub(crate) fn pixels_mut(&mut self) -> &mut [Rgba] {
        &mut self.pixels
    }

    /// The position of (x, y) in `pixels`, if it lies inside the image.
    pub fn index(&self, x: i32, y: i32) -> Option<usize> {
        let (x, y) = (u32::try_from(x).ok()?, u32::try_from(y).ok()?);
        (x < self.width && y < self.height).then(|| (y * self.width + x) as usize)
    }

    pub fn get(&self, x: i32, y: i32) -> Option<Rgba> {
        self.index(x, y).map(|i| self.pixels[i])
    }

    /// Sets a pixel; points outside the image are ignored.
    pub fn set(&mut self, x: i32, y: i32, color: Rgba) {
        if let Some(i) = self.index(x, y) {
            self.pixels[i] = color;
        }
    }

    pub fn map(&mut self, f: impl Fn(Rgba) -> Rgba) {
        for p in &mut self.pixels {
            *p = f(*p);
        }
    }

    pub fn flip_horizontal(&mut self) {
        for row in self.pixels.chunks_exact_mut(self.width as usize) {
            row.reverse();
        }
    }

    pub fn flip_vertical(&mut self) {
        let rows: Vec<&[Rgba]> = self.pixels.chunks_exact(self.width as usize).rev().collect();
        self.pixels = rows.concat();
    }

    /// Rotates a quarter turn clockwise.
    pub fn rotate_clockwise(&mut self) {
        self.transpose();
        self.flip_horizontal();
    }

    /// Rotates a quarter turn counter-clockwise.
    pub fn rotate_counter_clockwise(&mut self) {
        self.transpose();
        self.flip_vertical();
    }

    fn transpose(&mut self) {
        let (w, h) = (self.width as usize, self.height as usize);
        self.pixels = (0..w * h).map(|i| self.pixels[(i % h) * w + i / h]).collect();
        (self.width, self.height) = (self.height, self.width);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn px(n: u8) -> Rgba {
        Rgba::new(n, 0, 0, 255)
    }

    /// 3×2: 1 2 3 / 4 5 6
    fn sample() -> Image {
        let mut img = Image::new(3, 2, Rgba::TRANSPARENT);
        for (i, n) in (1..=6).enumerate() {
            img.set(i as i32 % 3, i as i32 / 3, px(n));
        }
        img
    }

    fn reds(img: &Image) -> Vec<u8> {
        img.pixels().iter().map(|p| p.r).collect()
    }

    #[test]
    fn new_fills_and_has_at_least_one_pixel() {
        let img = Image::new(2, 3, Rgba::WHITE);
        assert_eq!((img.width(), img.height()), (2, 3));
        assert!(img.pixels().iter().all(|p| *p == Rgba::WHITE));
        assert_eq!(img.pixels().len(), 6);
        let tiny = Image::new(0, 0, Rgba::WHITE);
        assert_eq!((tiny.width(), tiny.height()), (1, 1));
    }

    #[test]
    fn get_and_set_ignore_points_outside() {
        let mut img = sample();
        assert_eq!(img.get(2, 1), Some(px(6)));
        assert_eq!(img.get(3, 0), None);
        assert_eq!(img.get(0, 2), None);
        assert_eq!(img.get(-1, 0), None);
        assert_eq!(img.get(0, -1), None);
        let before = img.clone();
        img.set(3, 0, Rgba::WHITE);
        img.set(-1, -1, Rgba::WHITE);
        assert_eq!(img, before);
        assert_eq!(img.index(1, 1), Some(4));
    }

    #[test]
    fn rgba8_round_trip() {
        let img = sample();
        let bytes = img.to_rgba8();
        assert_eq!(&bytes[..8], &[1, 0, 0, 255, 2, 0, 0, 255]);
        assert_eq!(Image::from_rgba8(3, 2, &bytes), Some(img));
        assert_eq!(Image::from_rgba8(3, 1, &bytes), None);
        assert_eq!(Image::from_rgba8(0, 2, &[]), None);
        assert_eq!(Image::from_rgba8(2, 0, &[]), None);
    }

    #[test]
    fn cairo_argb_is_native_endian_premultiplied() {
        let img = Image::new(1, 1, Rgba::new(255, 0, 0, 128));
        assert_eq!(img.to_cairo_argb(), 0x80_80_00_00u32.to_ne_bytes().to_vec());
    }

    #[test]
    fn map_changes_every_pixel() {
        let mut img = sample();
        img.map(Rgba::inverted);
        assert_eq!(reds(&img), vec![254, 253, 252, 251, 250, 249]);
    }

    #[test]
    fn flips() {
        let mut img = sample();
        img.flip_horizontal();
        assert_eq!(reds(&img), vec![3, 2, 1, 6, 5, 4]);
        let mut img = sample();
        img.flip_vertical();
        assert_eq!(reds(&img), vec![4, 5, 6, 1, 2, 3]);
    }

    #[test]
    fn rotations_swap_the_size() {
        let mut img = sample();
        img.rotate_clockwise();
        assert_eq!((img.width(), img.height()), (2, 3));
        assert_eq!(reds(&img), vec![4, 1, 5, 2, 6, 3]);
        let mut img = sample();
        img.rotate_counter_clockwise();
        assert_eq!((img.width(), img.height()), (2, 3));
        assert_eq!(reds(&img), vec![3, 6, 2, 5, 1, 4]);
    }
}
