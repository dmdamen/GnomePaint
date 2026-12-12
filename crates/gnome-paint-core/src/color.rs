//! Colours with straight (not premultiplied) alpha.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const TRANSPARENT: Rgba = Rgba::new(0, 0, 0, 0);
    pub const BLACK: Rgba = Rgba::new(0, 0, 0, 255);
    pub const WHITE: Rgba = Rgba::new(255, 255, 255, 255);

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Rgba {
        Rgba { r, g, b, a }
    }

    /// This colour painted on top of `below` (Porter-Duff "over").
    pub fn over(self, below: Rgba) -> Rgba {
        let sa = f32::from(self.a) / 255.0;
        let da = f32::from(below.a) / 255.0 * (1.0 - sa);
        let out = sa + da;
        if out == 0.0 {
            return Rgba::TRANSPARENT;
        }
        let mix = |s: u8, d: u8| ((f32::from(s) * sa + f32::from(d) * da) / out).round() as u8;
        Rgba {
            r: mix(self.r, below.r),
            g: mix(self.g, below.g),
            b: mix(self.b, below.b),
            a: (out * 255.0).round() as u8,
        }
    }

    /// The same colour with its alpha scaled by `opacity` (255 = unchanged).
    pub fn with_opacity(self, opacity: u8) -> Rgba {
        Rgba { a: scale(self.a, opacity), ..self }
    }

    pub fn inverted(self) -> Rgba {
        Rgba { r: 255 - self.r, g: 255 - self.g, b: 255 - self.b, a: self.a }
    }

    /// The grey with the same brightness (ITU-R BT.601 luma).
    pub fn gray(self) -> Rgba {
        let luma = (u32::from(self.r) * 299 + u32::from(self.g) * 587 + u32::from(self.b) * 114 + 500) / 1000;
        let l = luma as u8;
        Rgba { r: l, g: l, b: l, a: self.a }
    }

    /// The largest difference in any channel, alpha included.
    pub fn distance(self, other: Rgba) -> u8 {
        [self.r.abs_diff(other.r), self.g.abs_diff(other.g), self.b.abs_diff(other.b), self.a.abs_diff(other.a)]
            .into_iter()
            .max()
            .unwrap_or(0)
    }

    /// Cairo's ARGB32 pixel: premultiplied, in a native-endian u32.
    pub fn premultiplied_argb(self) -> u32 {
        let pre = |c: u8| scale(c, self.a);
        u32::from_be_bytes([self.a, pre(self.r), pre(self.g), pre(self.b)])
    }
}

/// `value * factor / 255`, rounded.
fn scale(value: u8, factor: u8) -> u8 {
    ((u32::from(value) * u32::from(factor) + 127) / 255) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgba = Rgba::new(255, 0, 0, 255);
    const BLUE: Rgba = Rgba::new(0, 0, 255, 255);

    #[test]
    fn opaque_over_anything_is_itself() {
        assert_eq!(RED.over(BLUE), RED);
        assert_eq!(RED.over(Rgba::TRANSPARENT), RED);
    }

    #[test]
    fn transparent_over_anything_leaves_it() {
        assert_eq!(Rgba::TRANSPARENT.over(BLUE), BLUE);
        assert_eq!(Rgba::TRANSPARENT.over(Rgba::TRANSPARENT), Rgba::TRANSPARENT);
    }

    #[test]
    fn half_red_over_blue_mixes() {
        assert_eq!(Rgba::new(255, 0, 0, 128).over(BLUE), Rgba::new(128, 0, 127, 255));
    }

    #[test]
    fn half_over_half_adds_coverage_and_weighs_colour() {
        let c = Rgba::new(255, 0, 0, 128).over(Rgba::new(0, 0, 255, 128));
        assert_eq!(c, Rgba::new(170, 0, 85, 192));
    }

    #[test]
    fn opacity_scales_alpha_only() {
        assert_eq!(RED.with_opacity(128), Rgba::new(255, 0, 0, 128));
        assert_eq!(Rgba::new(1, 2, 3, 100).with_opacity(255), Rgba::new(1, 2, 3, 100));
        assert_eq!(RED.with_opacity(0).a, 0);
    }

    #[test]
    fn inverted_keeps_alpha() {
        assert_eq!(Rgba::new(0, 100, 255, 7).inverted(), Rgba::new(255, 155, 0, 7));
    }

    #[test]
    fn gray_uses_luma_weights() {
        assert_eq!(RED.gray(), Rgba::new(76, 76, 76, 255));
        assert_eq!(Rgba::new(0, 255, 0, 9).gray(), Rgba::new(150, 150, 150, 9));
        assert_eq!(BLUE.gray(), Rgba::new(29, 29, 29, 255));
        assert_eq!(Rgba::WHITE.gray(), Rgba::WHITE);
    }

    #[test]
    fn distance_is_largest_channel_difference() {
        assert_eq!(RED.distance(RED), 0);
        assert_eq!(Rgba::new(10, 0, 0, 0).distance(Rgba::new(0, 3, 0, 0)), 10);
        assert_eq!(Rgba::new(0, 0, 0, 0).distance(Rgba::new(0, 30, 0, 0)), 30);
        assert_eq!(Rgba::new(0, 0, 40, 0).distance(Rgba::new(0, 0, 0, 0)), 40);
        assert_eq!(Rgba::new(0, 0, 0, 50).distance(Rgba::new(0, 0, 0, 0)), 50);
    }

    #[test]
    fn premultiplied_argb_layout() {
        assert_eq!(Rgba::new(255, 128, 1, 255).premultiplied_argb(), 0xff_ff_80_01);
        assert_eq!(Rgba::new(255, 255, 255, 128).premultiplied_argb(), 0x80_80_80_80);
        assert_eq!(Rgba::new(200, 100, 50, 0).premultiplied_argb(), 0);
    }
}
