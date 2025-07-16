#![feature(round_char_boundary)]
#![feature(bigint_helper_methods)]

use std::cmp::max;
use std::num::NonZero;
use std::time::{Duration, Instant};

use display_interface::DisplayError;
use embedded_graphics::{
    mono_font::{ascii::FONT_6X10, MonoTextStyleBuilder},
    pixelcolor::BinaryColor,
    prelude::*,
    text::{Baseline, Text},
};
use esp_idf_hal::adc::{AdcContConfig, AdcContDriver, AdcMeasurement, Attenuated};
use esp_idf_hal::delay::TickType;
use esp_idf_hal::gpio::*;
use esp_idf_hal::i2c::*;
use esp_idf_hal::peripheral::Peripheral;
use esp_idf_hal::prelude::*;
use esp_idf_hal::task::notification::Notification;
use esp_idf_hal::sys::EspError;
use ssd1306::{prelude::*, I2CDisplayInterface, Ssd1306};
use ssd1306::mode::BufferedGraphicsMode;

use smart_leds::SmartLedsWrite;
use ws2812_esp32_rmt_driver::Ws2812Esp32Rmt;

use visor_common::{
    Animation, AuraColor, DisplayMessage, BRIGHTNESS_DEFAULT, BRIGHTNESS_MAX, BRIGHTNESS_MIN,
};

use self::{aura::*, ble::*, display::*, sensors::*};

mod aura;
mod ble;
mod colors;
mod display;
mod hsv_colors;
#[allow(dead_code)]
mod image {
    include!(concat!(env!("OUT_DIR"), "/images.rs"));
}
mod sensors;

const GEIGER_COUNTER_NOTIFICATION: u32 = 0x0000_0001;

fn init_i2c<'d>(
        i2c: impl Peripheral<P: I2c> + 'd,
        sda: impl Peripheral<P = impl InputPin + OutputPin> + 'd,
        scl: impl Peripheral<P = impl InputPin + OutputPin> + 'd,
    ) -> Result<I2cDriver<'d>, EspError> {
    let config = I2cConfig::new().baudrate(400.kHz().into());
    I2cDriver::new(i2c, sda, scl, &config)
}

fn init_hud<'a, 'd>(i2c: &'a mut I2cDriver<'d>) -> Result<Ssd1306<I2CInterface<&'a mut I2cDriver<'d>>, DisplaySize128x64, BufferedGraphicsMode<DisplaySize128x64>>, DisplayError> {
    let interface = I2CDisplayInterface::new(i2c);
    let mut hud_display = Ssd1306::new(
        interface,
        DisplaySize128x64,
        DisplayRotation::Rotate0,
    ).into_buffered_graphics_mode();
    hud_display.init()?;

    hud_display.clear(BinaryColor::Off)?;
    hud_display.flush()?;
    Ok(hud_display)
}

fn main() -> Result<(), EspError> {

    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();
    log::info!("beep~");

    let bt = Bluetooth::setup().unwrap();
    log::info!("bluetooth le initialized");

    log::info!("opening peripherals...");
    let peripherals = esp_idf_hal::peripherals::Peripherals::take().unwrap();

    log::info!("initializing i2c...");
    let i2c = peripherals.i2c0;
    let sda = peripherals.pins.gpio5;
    let scl = peripherals.pins.gpio6;
    let mut i2c_driver = init_i2c(i2c, sda, scl).unwrap();
    let mut hud_display =
        match init_hud(&mut i2c_driver) {
            Ok(hud) => {
                log::info!("i2c hud_display initialized.");
                Some(hud)
            },
            Err(e) => {
                log::warn!("failed to initialize hud: {:?}", e);
                None
            },
        };

    let text_style = MonoTextStyleBuilder::new()
        .font(&FONT_6X10)
        .text_color(BinaryColor::On)
        .build();

    log::info!("initializing ws2812 display...");
    let display_pin = peripherals.pins.gpio0;
    let display_rmt = peripherals.rmt.channel0;
    let mut display = Display::new(display_rmt, display_pin).unwrap();
    display.set_brightness(BRIGHTNESS_DEFAULT);
    display.animation(Animation::Boot);
    let wristband_pin = peripherals.pins.gpio1;
    let wristband_rmt = peripherals.rmt.channel1;
    let mut ws2812 = Ws2812Esp32Rmt::new(wristband_rmt, wristband_pin).unwrap();
    let mut aura = AuraField::new(AuraColor::Rainbow);
    log::info!("acquired ws2812 driver");

    log::info!("initializing geiger counter input...");
    let mut count_in = PinDriver::input(peripherals.pins.gpio10).unwrap();
    count_in.set_interrupt_type(InterruptType::NegEdge).unwrap();
    // This is not documented clearly. Floating appears to be the default mode for Arduino inputs,
    // and the guides do not set any particular pull-[down,mode] so floating it shall be.
    count_in.set_pull(Pull::Floating).unwrap();
    // prepare communication channel
    let notification = Notification::new();
    let waker = notification.notifier();

    // register interrupt callback, here it's a closure on stack
    unsafe {
        count_in
            .subscribe_nonstatic(move || {
                waker.notify(NonZero::new(GEIGER_COUNTER_NOTIFICATION).unwrap());
            })
            .unwrap();
    }
    count_in.enable_interrupt().unwrap();
    log::info!("geiger counter initialized.");

    log::info!("Initializing ADC.");
    let config = AdcContConfig::default();

    let adc_1_channel_0 = Attenuated::db11(peripherals.pins.gpio4);
    let mut adc = AdcContDriver::new(peripherals.adc1, &config, adc_1_channel_0)?;

    adc.start()?;

    // Default to just read 100 measurements per each read
    let mut samples = [AdcMeasurement::default(); 100];
    log::info!("ADC started.");

    // The `sensors` structure shall hold the sensor data (also used for drawing).
    let mut sensors = Sensors::new();
    let mut hud_update_request = true;

    loop {
        let render_start = Instant::now();
        sensors.timer = render_start;

        // Update incoming data.
        if let Ok(num_read) = adc.read(&mut samples, 10) {
            //log::info!("Read {} measurements.", num_read);
            if num_read > 0 {
                let average: i32 = samples[0..num_read].iter()
                    .map(|d| d.data() as i32)
                    .sum::<i32>() / (num_read as i32);
                let volume = samples[0..num_read].iter()
                    .map(|d| (d.data() as i32 - average as i32).abs() as u16)
                    .max().unwrap();
                sensors.volume = volume;
                //log::info!("Average: {}, Volume: {}", average, volume);
            }
        }

        // Bluetooth handling.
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
                    DisplayMessage::BackgroundAnimation(anim) => display.background(anim),
                },
            }
        }

        // Single LED with RGB color.
        let color = aura.render(Instant::now());
        let pixels = std::iter::repeat(color).take(1);
        ws2812.write(pixels).unwrap();
        let sleep = max(
            display.render(&sensors).unwrap().unwrap_or(Duration::from_millis(1000)),
            Duration::from_millis(40),
        );

        // HUD drawing.
        if hud_update_request {
            hud_update_request = false;

            if let Some(ref mut hud_display) = hud_display {
                hud_display.clear(BinaryColor::Off).unwrap();
                Text::with_baseline("Hello world!", Point::zero(), text_style, Baseline::Top)
                    .draw(hud_display)
                    .unwrap();
                Text::with_baseline(&format!("{}", sensors.uptime().as_millis()), Point::new(0, 16), text_style, Baseline::Top)
                    .draw(hud_display)
                    .unwrap();
                Text::with_baseline(
                        &format!("{}mBq", sensors.mBq()),
                        Point::new(0, 32),
                        text_style,
                        Baseline::Top)
                    .draw(hud_display)
                    .unwrap();
                hud_display.flush().unwrap();
            }
        }

        let render_end = Instant::now();
        let mut render_duration = render_end - render_start;
        while sleep > render_duration {
            // Handle interrupt messages.
            if let Some(bits) = notification.wait(TickType::new_millis((sleep - render_duration).as_millis().try_into().unwrap()).into()) {
                if bits.get() & GEIGER_COUNTER_NOTIFICATION != 0 {
                    count_in.enable_interrupt().unwrap();

                    sensors.count();

                    // Display on visor.
                    display.count_event();
                    // Display on HUD.
                    hud_update_request = true;
                }
            }

            render_duration = Instant::now() - render_start;
        }
    }
}
