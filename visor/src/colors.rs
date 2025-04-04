use std::num::{Saturating, Wrapping};
use cichlid::{ColorRGB, HSV};
use embedded_graphics::{
    pixelcolor::Rgb888,
    prelude::*,
};
use rand::random;

pub const BLACK: Rgb888 = Rgb888::BLACK;
pub const GREEN: Rgb888 = Rgb888::new(0x04, 0x42, 0x03);
pub const ORANGE: Rgb888 = Rgb888::new(0xF7, 0x96, 0x5B);
pub const PURPLE: Rgb888 = Rgb888::new(0x44, 0x07, 0x29);
pub const RED: Rgb888 = Rgb888::RED;
pub const YELLOW: Rgb888 = Rgb888::new(0xFF, 0xC9, 0x5C);

fn lerp(start: u8, end: u8, factor: u8) -> u8 {
    if end >= start {
        // The high byte of multiplication is a convenient interpolation on the scale [0, 256[.
        start + ((end - start).widening_mul(factor)).1
    } else {
        start - ((start - end).widening_mul(factor)).1
    }
}

fn circular_lerp(start: u8, end: u8, factor: u8) -> u8 {
    // Should the interpolation pass through 0 or not?
    // delta is the distance if avoiding 0.
    let delta = end.abs_diff(start);
    if delta > u8::MAX/2 {
        // But in which way should the interpolation pass through 0?
        // Whichever way, we know how far from the starting point to go.
        let lerp_delta = lerp(0, u8::MAX - delta + 1, factor);
        if end >= start {
            start.wrapping_sub(lerp_delta)
        } else {
            start.wrapping_add(lerp_delta)
        }
    } else {
        // No: simply linearly interpolate as if nothing is wrong.
        lerp(start, end, factor)
    }
}

pub fn hsv_interpolate(start: HSV, end: HSV, factor: u8) -> HSV {
    // Interpolate towards the correct hue if the saturation/value is not set.
    // (This is something of a workaround for the fact that `HSV` space is treated
    // here as a cube with the hue faces glued, instead of the perceptual cone.)
    let mut start: HSV = start;
    let mut end: HSV = end;
    if end.v == 0 || end.s == 0 {
        end.h = start.h;
    }
    if start.v == 0 || start.s == 0 {
        start.h = end.h;
    }

    HSV::new(
        circular_lerp(start.h, end.h, factor),
        lerp(start.s, end.s, factor),
        lerp(start.v, end.v, factor),
    )
}

pub fn hsv_to_rgb(hsv: HSV) -> Rgb888 {
    let mut rgb = if hsv.s == 0 {
        // This works around an apparent bug with zero-saturation grayscales.
        ColorRGB::new(hsv.v, hsv.v, hsv.v)
    } else {
        hsv.to_rgb_rainbow()
    };
    // Scale to ensure the rainbow fits into max values.
    rgb.scale_from_other(cichlid::ColorRGB::new(Rgb888::MAX_R, Rgb888::MAX_G, Rgb888::MAX_B));
    Rgb888::new(rgb.r, rgb.g, rgb.b)
}

fn random_offset_wrapping(base: u8, scale: u8) -> u8 {
    let base = Wrapping(base);
    let (add, sub) = if scale == 0 {
        (Wrapping(random::<u8>()), Wrapping(random::<u8>()))
    } else {
        (Wrapping(random::<u8>() % scale), Wrapping(random::<u8>() % scale))
    };
    (base + add - sub).0
}

fn random_offset_saturating(base: u8, scale: u8) -> u8 {
    let base = Saturating(base);
    let (add, sub) = if scale == 0 {
        (Saturating(random::<u8>()), Saturating(random::<u8>()))
    } else {
        (Saturating(random::<u8>() % scale), Saturating(random::<u8>() % scale))
    };
    (base + add - sub).0
}

/// Random variation of a base color.
pub fn shift_color(base: HSV) -> HSV {
    HSV::new(
        random_offset_wrapping(base.h, 16),
        random_offset_saturating(base.s, 32),
        random_offset_saturating(base.v, 64),
    )
}

pub trait Blend {
    fn blend(&self, other: &Self, value: u8) -> Self;
}

impl Blend for HSV {
    fn blend(&self, other: &Self, value: u8) -> Self {
        hsv_interpolate(*self, *other, value)
    }
}

impl Blend for Rgb888 {
    fn blend(&self, other: &Self, value: u8) -> Self {
        // TODO: implement `rgb_to_hsv` so we can do:
        //  hsv_to_rgb(hsv_interpolate(rgb_to_hsv(*self), rgb_to_hsv(*other), value))
        // which will give a nicer gradient.
        let mut out = ColorRGB::new(self.r(), self.g(), self.b());
        out.blend(ColorRGB::new(other.r(), other.g(), other.b()), value);
        Rgb888::new(out.r, out.g, out.b)
    }
}
