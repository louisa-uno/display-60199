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
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("failed to build tokio runtime");
    if let Err(e) = rt.block_on(real_main()) {
        println!("{:#?}", e);
    }
}

async fn real_main() -> color_eyre::Result<()> {
    let session = bluer::Session::new().await?;
    let adapter = session.default_adapter().await?;
    tracing::info!("acquired adapter");
    let device = adapter.device(DEVICE_ADDRESS)?;
    tracing::info!("connecting to device...");
    device.connect().await?;
    tracing::info!("connected!");
    let bluetooth = find_characteristics(&device).await?;
    bluetooth.brightness.write(&[8]).await?;
    bluetooth.display.write(&[0, 0]).await?;
    Ok(())
}

struct Bluetooth {
    brightness: bluer::gatt::remote::Characteristic,
    display: bluer::gatt::remote::Characteristic,
}

async fn find_characteristics(device: &bluer::Device) -> color_eyre::Result<Bluetooth> {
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
