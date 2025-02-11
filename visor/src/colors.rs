use cichlid::HSV;
use embedded_graphics::{
    pixelcolor::Rgb888,
    prelude::*,
};

pub const BLACK: Rgb888 = Rgb888::BLACK;
pub const GREEN: Rgb888 = Rgb888::new(0x04, 0x42, 0x03);
pub const PURPLE: Rgb888 = Rgb888::new(0x44, 0x07, 0x29);
pub const RED: Rgb888 = Rgb888::RED;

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
    HSV::new(
        circular_lerp(start.h, end.h, factor),
        lerp(start.s, end.s, factor),
        lerp(start.v, end.v, factor),
    )
}

pub fn hsv_to_rgb(hsv: HSV) -> Rgb888 {
    let mut rgb = hsv.to_rgb_rainbow();
    rgb.scale_from_other(cichlid::ColorRGB::new(Rgb888::MAX_R, Rgb888::MAX_G, Rgb888::MAX_B));
    // make sure the rainbow fits into max values
    Rgb888::new(rgb.r, rgb.g, rgb.b)
}

