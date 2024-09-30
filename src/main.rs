use esp_idf_hal::gpio::{PinDriver, Pull};

use self::display::*;

mod display;
#[allow(dead_code)]
mod image {
    include!(concat!(env!("OUT_DIR"), "/images.rs"));
}

fn main() {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    log::info!("beep~");

    let peripherals = esp_idf_hal::peripherals::Peripherals::take().unwrap();
    let led_pin = peripherals.pins.gpio0;
    let rmt = peripherals.rmt.channel0;
    let mut display = Display::new(rmt, led_pin).unwrap();
    display.expression(Expression::EyesOpen);
    log::info!("acquired ws2812 driver");

    let mut dip1 = PinDriver::input(peripherals.pins.gpio4).unwrap();
    dip1.set_pull(Pull::Down).unwrap();
    let mut dip2 = PinDriver::input(peripherals.pins.gpio5).unwrap();
    dip2.set_pull(Pull::Down).unwrap();
    log::info!("dip pull down set");

    let mut time = std::time::Instant::now();
    //display.scroll_text("hello world, this is unit 440729", "");
    //display.awawawa();
    display.expression(Expression::Happy);

    loop {
        if std::time::Instant::now().duration_since(time) > std::time::Duration::from_secs(5) {
            time = std::time::Instant::now();
            //display.animation(Animation::Wink);
        }
        display.set_brightness(get_brightness(&mut dip1, &mut dip2).unwrap());
        let sleep = display.render().unwrap().unwrap_or(1000);
        std::thread::sleep(std::time::Duration::from_millis(sleep));
    }
}

fn get_brightness<
    P1: embedded_hal::digital::InputPin<Error = E>,
    P2: embedded_hal::digital::InputPin<Error = E>,
    E,
>(
    pin1: &mut P1,
    pin2: &mut P2,
) -> Result<u8, E> {
    let mut b = 8;
    if pin1.is_high()? {
        b += 16;
    }
    if pin2.is_high()? {
        b += 8;
    }
    Ok(b)
}
