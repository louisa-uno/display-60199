#![feature(round_char_boundary)]

use visor_common::{
    Animation, DisplayMessage, BRIGHTNESS_DEFAULT, BRIGHTNESS_MAX, BRIGHTNESS_MIN,
};

use self::{ble::*, display::*};

mod ble;
mod display;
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

    let peripherals = esp_idf_hal::peripherals::Peripherals::take().unwrap();
    let led_pin = peripherals.pins.gpio0;
    let rmt = peripherals.rmt.channel0;
    let mut display = Display::new(rmt, led_pin).unwrap();
    display.set_brightness(BRIGHTNESS_DEFAULT);
    display.expression(Expression::Dollcode44203);
    log::info!("acquired ws2812 driver");

    let mut time = std::time::Instant::now();

    loop {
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
                },
            }
        }
        if std::time::Instant::now().duration_since(time) > std::time::Duration::from_secs(5) {
            time = std::time::Instant::now();
        }
        let sleep = display.render().unwrap().unwrap_or(1000);
        std::thread::sleep(std::time::Duration::from_millis(sleep));
    }
}
