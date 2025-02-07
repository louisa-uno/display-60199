#![feature(round_char_boundary)]
#![feature(bigint_helper_methods)]

use rand::random;
use smart_leds::{RGB8, SmartLedsWrite};
use ws2812_esp32_rmt_driver::Ws2812Esp32Rmt;

use visor_common::{
    Animation, DisplayMessage, BRIGHTNESS_DEFAULT, BRIGHTNESS_MAX, BRIGHTNESS_MIN,
};

use self::{ble::*, display::*};

mod ble;
mod colors;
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
    let display_pin = peripherals.pins.gpio0;
    let display_rmt = peripherals.rmt.channel0;
    let mut display = Display::new(display_rmt, display_pin).unwrap();
    display.set_brightness(BRIGHTNESS_DEFAULT);
    display.animation(Animation::Boot);
    let wristband_pin = peripherals.pins.gpio1;
    let wristband_rmt = peripherals.rmt.channel1;
    let mut ws2812 = Ws2812Esp32Rmt::new(wristband_rmt, wristband_pin).unwrap();
    log::info!("acquired ws2812 driver");

    let mut time = std::time::Instant::now();

    loop {
        // Single LED with RED color.
        let pixels = std::iter::repeat(RGB8::new(random::<u8>() % 64, random::<u8>(), random::<u8>() % 128)).take(1);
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
