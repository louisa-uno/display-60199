#![feature(round_char_boundary)]
#![feature(bigint_helper_methods)]

use std::cmp::max;
use std::time::{Duration, Instant};

use smart_leds::SmartLedsWrite;
use ws2812_esp32_rmt_driver::Ws2812Esp32Rmt;

use visor_common::{
    Animation, AuraColor, DisplayMessage, BRIGHTNESS_DEFAULT, BRIGHTNESS_MAX, BRIGHTNESS_MIN,
};

use self::{aura::*, ble::*, display::*};

mod aura;
mod ble;
mod colors;
mod display;
mod hsv_colors;
#[allow(dead_code)]
mod image {
    include!(concat!(env!("OUT_DIR"), "/images.rs"));
}

fn main() {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();
    log::info!("beep~");

    let bt = Bluetooth::setup().unwrap();
    log::info!("bluetooth le initialized");

    log::info!("opening peripherals...");
    let peripherals = esp_idf_hal::peripherals::Peripherals::take().unwrap();

    log::info!("initializing ws2812 display...");
    let display_pin = peripherals.pins.gpio0;
    let display_rmt = peripherals.rmt.channel0;
    let mut display = Display::new(display_rmt, display_pin).unwrap();
    display.set_brightness(BRIGHTNESS_DEFAULT);
    display.animation(Animation::Boot);
    let wristband_pin = peripherals.pins.gpio1;
    let wristband_rmt = peripherals.rmt.channel1;
    let mut ws2812 = Ws2812Esp32Rmt::new(wristband_rmt, wristband_pin).unwrap();
    let mut aura = AuraField::new(AuraColor::Pride);
    log::info!("acquired ws2812 driver");

    let start = Instant::now();
    loop {
        let render_start = Instant::now();

        // Single LED with RGB color.
        let color = aura.render(Instant::now());
        let pixels = std::iter::repeat(color).take(1);
        ws2812.write(pixels).unwrap();

        while let Ok(m) = bt.data_rx.try_recv() {
            match m {
                BtMessage::SetBrightness(b) => {
                    display.set_brightness(b.clamp(BRIGHTNESS_MIN, BRIGHTNESS_MAX));
                }
                BtMessage::SetDisplay(d) => match d {
                    DisplayMessage::Expression(expr) => display.expression(expr),
                    DisplayMessage::Animation(anim) => display.animation(anim),
                    DisplayMessage::Text(deco, text) => display.text(deco, text),
                    DisplayMessage::Color(color) => display.color(color),
                    DisplayMessage::Aura(color) => {
                        display.set_aura_color(color);
                        aura.set_base(color);
                    },
                },
            }
        }
        let render_end = Instant::now();
        let render_duration = render_end - render_start;
        log::info!("rendered in {} ms", render_duration.as_millis());
        let sleep = max(
            display.render(Instant::now()).unwrap().unwrap_or(Duration::from_millis(1000)),
            Duration::from_millis(40),
        );
        if sleep > render_duration {
            std::thread::sleep(sleep - render_duration);
        }
    }
}
