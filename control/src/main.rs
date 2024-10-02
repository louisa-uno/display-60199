use dioxus::prelude::*;

// Result::unwrap is not const, so do it like this
macro_rules! uuid {
    ($e:expr) => {
        match bluer::Uuid::try_parse($e) {
            Ok(v) => v,
            Err(_) => panic!(),
        }
    };
}

const DEVICE_ADDRESS: bluer::Address = bluer::Address::new([0x40, 0x4c, 0xca, 0x44, 0x8e, 0xd2]);
const SERVICE_UUID: bluer::Uuid = uuid!("3dde6590-6f5f-4539-856c-e7a642ed6f25");
const BRIGHTNESS_CHARACTERISTIC_UUID: bluer::Uuid = uuid!("ce29c55e-46ae-425f-8019-4566291d9d27");
const DISPLAY_CHARACTERISTIC_UUID: bluer::Uuid = uuid!("46547e03-79d8-4cce-b828-96d8d78f7d48");

fn main() {
    color_eyre::install().expect("failed to install eyre");
    use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer())
        .with(
            tracing_subscriber::EnvFilter::builder()
                .with_default_directive(tracing_subscriber::filter::LevelFilter::INFO.into())
                .from_env()
                .expect("failed to parse log config"),
        )
        .init();

    launch(app);
}

#[derive(Debug, Clone)]
struct Bluetooth {
    brightness: bluer::gatt::remote::Characteristic,
    display: bluer::gatt::remote::Characteristic,
}

async fn find_characteristics() -> color_eyre::Result<Bluetooth> {
    let session = bluer::Session::new().await?;
    let adapter = session.default_adapter().await?;
    tracing::info!("acquired adapter");
    let device = adapter.device(DEVICE_ADDRESS)?;
    tracing::info!("connecting to device...");
    device.connect().await?;
    tracing::info!("connected!");
    let mut brightness = None;
    let mut display = None;
    for service in device.services().await? {
        if service.uuid().await? == SERVICE_UUID {
            for char in service.characteristics().await? {
                match char.uuid().await? {
                    BRIGHTNESS_CHARACTERISTIC_UUID => {
                        brightness.replace(char);
                    }
                    DISPLAY_CHARACTERISTIC_UUID => {
                        display.replace(char);
                    }
                    _ => {}
                }
            }
        }
    }

    match (brightness, display) {
        (Some(brightness), Some(display)) => Ok(Bluetooth {
            brightness,
            display,
        }),
        _ => Err(color_eyre::eyre::eyre!("characteristics not found")),
    }
}

fn app() -> Element {
    let bluetooth = use_resource(|| find_characteristics());
    let mut bluetooth_signal = use_signal(|| Option::<Bluetooth>::None);
    // do not under any circumstances read this again because then infinite loop :3

    match &*bluetooth.read_unchecked() {
        Some(Ok(bluetooth)) => {
            *bluetooth_signal.write() = Some(bluetooth.clone());
            rsx! { input_rendering_stuff { bluetooth: bluetooth_signal } }
        }
        Some(Err(e)) => {
            rsx! {
                "error: {e}"
            }
        }
        None => rsx! { "connecting..." },
    }
}

#[component]
fn input_rendering_stuff(bluetooth: Signal<Option<Bluetooth>>) -> Element {
    // we've been called with what is definitely a successful connection, so unwrap this and put it into global context
    use_context_provider::<Bluetooth>(|| bluetooth.unwrap());
    let brightness = use_signal(|| 16);
    rsx! {
        h1 { "⛧-440729 visor control interface" },
        render_brightness { brightness },
    }
}

#[component]
fn render_brightness(mut brightness: Signal<u8>) -> Element {
    let b = *brightness.read();
    let bluetooth = use_context::<Bluetooth>();
    rsx! {
        label { r#for: "brightness", "brightness" },
        input {
            id: "brightness", r#type: "range",
            min: 8, max: 32, step: 1,
            value: b as i64,
            // oninput is called immediately when sliding the slider, so use that for updating the signal
            oninput: move |ev: Event<FormData>| {
                *brightness.write() = ev.data().parsed().unwrap();
            },
            // onchange is called only when releasing the slider, so use that for sending bluetooth data
            onchange: move |ev: Event<FormData>| {
                // aaaaa fuck this is hacky!!
                let brightness_characteristic = bluetooth.brightness.clone();
                let new_value = ev.data().parsed().unwrap();
                spawn(async move {
                    if let Err(e) = brightness_characteristic.write(&[new_value]).await {
                        tracing::warn!("failed to update brightness: {e:?}");
                    }
                });
            }
        },
        "{brightness}"
    }
}
