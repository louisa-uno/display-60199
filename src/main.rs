use self::{ble::*, display::*};

mod ble;
mod display;
#[allow(dead_code)]
mod image {
    include!(concat!(env!("OUT_DIR"), "/images.rs"));
}

const DEFAULT_BRIGHTNESS: u8 = 16;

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
    display.expression(Expression::EyesOpen);
    log::info!("acquired ws2812 driver");

    let mut time = std::time::Instant::now();
    //display.scroll_text("hello world, this is unit 440729", "");
    //display.awawawa();
    display.expression(Expression::Happy);

    loop {
        if std::time::Instant::now().duration_since(time) > std::time::Duration::from_secs(5) {
            time = std::time::Instant::now();
            //display.animation(Animation::Wink);
        }
        let brightness = bt
            .get_brightness()
            .unwrap_or(DEFAULT_BRIGHTNESS)
            .clamp(8, 32);
        display.set_brightness(brightness);
        let sleep = display.render().unwrap().unwrap_or(1000);
        std::thread::sleep(std::time::Duration::from_millis(sleep));
    }
}
