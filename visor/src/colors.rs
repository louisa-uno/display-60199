use embedded_graphics::{
    pixelcolor::Rgb888,
    prelude::*,
};

pub const BLACK: Rgb888 = Rgb888::BLACK;
pub const GREEN: Rgb888 = Rgb888::new(0x04, 0x42, 0x03);
pub const PURPLE: Rgb888 = Rgb888::new(0x44, 0x07, 0x29);
pub const RED: Rgb888 = Rgb888::RED;

pub fn hsv_to_rgb(h: u8, s: u8, v: u8) -> Rgb888 {
    let hsv = cichlid::HSV::new(h, s, v);
    let mut rgb = hsv.to_rgb_rainbow();
    rgb.scale_from_other(cichlid::ColorRGB::new(Rgb888::MAX_R, Rgb888::MAX_G, Rgb888::MAX_B));
    // make sure the rainbow fits into max values
    Rgb888::new(rgb.r, rgb.g, rgb.b)
}

