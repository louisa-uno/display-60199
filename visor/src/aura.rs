use std::num::{Saturating, Wrapping};
use std::time::{Instant, Duration};
use cichlid::HSV;
use embedded_graphics::prelude::*;
use rand::random;
use smart_leds::RGB8;
use crate::colors::{hsv_interpolate, hsv_to_rgb};

pub struct AuraField {
    base: HSV,
    start: HSV, target: HSV,
    start_time: Instant, target_time: Instant,
}

const DURATION_MS: u64 = 2_000;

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

impl AuraField {
    pub fn new(base: HSV) -> Self {
        let mut result = AuraField {
            base: base,
            start: base,
            target: base,
            start_time: Instant::now(),
            target_time: Instant::now(),
        };
        result.update_target();
        result
    }

    fn update_target(&mut self) {
        self.target_time = self.start_time + Duration::from_millis(DURATION_MS);
        self.target = HSV::new(
            random_offset_wrapping(self.base.h, 16),
            random_offset_saturating(self.base.s, 32),
            random_offset_saturating(self.base.v, 64),
        );
        log::info!("target: {}, {}, {}", self.target.h, self.target.s, self.target.v);
    }

    pub fn render(&mut self, now: Instant) -> RGB8 {
        if now > self.target_time {
            self.start_time = self.target_time;
            self.start = self.target;
            self.update_target();
        }

        let color_hsv = hsv_interpolate(self.start, self.target, (((now - self.start_time).as_millis() * 256) as u64 / DURATION_MS) as u8);
        let color_rgb = hsv_to_rgb(color_hsv);
        RGB8::new(color_rgb.r(), color_rgb.g(), color_rgb.b())
    }
}
