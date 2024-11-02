use std::{collections::HashMap, mem::Discriminant};

use bluer::DeviceEvent;
use dioxus::{
    desktop::{Config, WindowBuilder},
    prelude::*,
};
use futures_util::{future::Either, StreamExt};
use tokio::task::JoinHandle;
use visor_common::{Animation, DisplayMessage, Expression, IntoEnumIterator};

mod stream;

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
const SERVICE_UUID: bluer::Uuid = uuid!(visor_common::BLE_UUID_VISOR_SERIVCE);
const BRIGHTNESS_CHARACTERISTIC_UUID: bluer::Uuid =
    uuid!(visor_common::BLE_UUID_BRIGHTNESS_CHARACTERISTIC);
const DISPLAY_CHARACTERISTIC_UUID: bluer::Uuid =
    uuid!(visor_common::BLE_UUID_DISPLAY_CHARACTERISTIC);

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

    LaunchBuilder::desktop()
        .with_cfg(
            Config::new()
                .with_window(WindowBuilder::new().with_title("⛧-440729 visor control interface")),
        )
        .launch(root);
}

#[derive(Debug, Clone)]
struct Bluetooth {
    brightness: bluer::gatt::remote::Characteristic,
    display: bluer::gatt::remote::Characteristic,
}

async fn find_characteristics(
    session: &mut Signal<Option<bluer::Session>>,
) -> color_eyre::Result<(
    Bluetooth,
    impl futures_util::Stream<Item = bluer::DeviceEvent>,
)> {
    if session.read().is_none() {
        session.write().replace(bluer::Session::new().await?);
    }
    let session = session.read();
    let session = session.as_ref().unwrap();
    let adapter = session.default_adapter().await?;
    tracing::info!("acquired adapter");
    let device = adapter.device(DEVICE_ADDRESS)?;
    tracing::info!("connecting to device...");
    device.connect().await?;
    tracing::info!("connected!");
    let events = device.events().await?;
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
        (Some(brightness), Some(display)) => Ok((
            Bluetooth {
                brightness,
                display,
            },
            events,
        )),
        _ => Err(color_eyre::eyre::eyre!("characteristics not found")),
    }
}

#[derive(Clone, Copy)]
struct AppProps {
    conn: Signal<ConnectionState>,
    brightness: Signal<u8>,
    session: Signal<Option<bluer::Session>>,
}

impl AppProps {
    fn new() -> Self {
        Self {
            conn: Signal::new(ConnectionState::Connecting),
            brightness: Signal::new(visor_common::BRIGHTNESS_DEFAULT),
            session: Signal::new(None),
        }
    }
}

#[derive(Debug, Clone)]
enum BluetoothServiceSignal {
    StartScan,
    SetBrightness(u8),
    SetDisplay(DisplayMessage),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConnectionState {
    Connected,
    Connecting,
    Disconnected,
}

#[derive(Debug, Clone)]
enum BluetoothServiceSignalWithTimeout {
    SetBrightness(u8),
}

async fn bluetooth_timeout_service_thingy(
    mut rx: UnboundedReceiver<BluetoothServiceSignalWithTimeout>,
    sender: Coroutine<BluetoothServiceSignal>,
) {
    let mut fut: HashMap<Discriminant<BluetoothServiceSignalWithTimeout>, JoinHandle<()>> =
        HashMap::new();
    let sender = sender.tx();
    while let Some(signal) = rx.next().await {
        let disc = std::mem::discriminant(&signal);
        let new_signal = match signal {
            BluetoothServiceSignalWithTimeout::SetBrightness(b) => {
                BluetoothServiceSignal::SetBrightness(b)
            }
        };
        let sender = sender.clone();
        let task = tokio::task::spawn(async move {
            tokio::time::sleep(tokio::time::Duration::from_millis(150)).await;
            tracing::trace!("sending signal to main task");
            let _ = sender.unbounded_send(new_signal);
        });
        if let Some(task) = fut.insert(disc, task) {
            tracing::trace!("aborting existing future for {:?}", disc);
            task.abort();
        }
    }
}

async fn bluetooth_handling_service_thingy(
    rx: UnboundedReceiver<BluetoothServiceSignal>,
    mut props: AppProps,
) {
    let mut bluetooth = None;

    let mut stream = self::stream::StreamCombinator::new(rx);
    while let Some(result) = stream.next().await {
        tracing::debug!("bluetooth service result: {result:?}");
        match result {
            Either::Left(BluetoothServiceSignal::StartScan) => {
                match find_characteristics(&mut props.session).await {
                    Ok((bt, events)) => {
                        if let Ok(b) = bt.brightness.read().await {
                            if let Some(b) = b.get(0) {
                                *props.brightness.write() = *b;
                            }
                        }
                        stream.set_events(events);
                        bluetooth.replace(bt);
                        *props.conn.write() = ConnectionState::Connected;
                    }
                    Err(e) => {
                        // TODO: display these errors somehow?
                        tracing::error!("error connecting to bluetooth: {e:?}");
                        *props.conn.write() = ConnectionState::Disconnected;
                    }
                }
            }
            Either::Left(BluetoothServiceSignal::SetBrightness(b)) => match &bluetooth {
                None => {
                    tracing::warn!("app signal brightness sent without connection");
                }
                Some(bt) => {
                    if let Err(e) = bt.brightness.write(&[b]).await {
                        tracing::error!("error setting brightness: {e:?}");
                        *props.conn.write() = ConnectionState::Disconnected;
                    } else {
                        tracing::trace!("bt brightness message sent");
                    }
                }
            },
            Either::Left(BluetoothServiceSignal::SetDisplay(disp)) => match &bluetooth {
                None => {
                    tracing::warn!("app signal expression sent without connection");
                }
                Some(bt) => {
                    let message = disp.serialize();
                    if let Err(e) = bt.display.write(&message[..]).await {
                        tracing::error!("error setting display: {e:?}");
                        *props.conn.write() = ConnectionState::Disconnected;
                    } else {
                        tracing::trace!("bt display message sent");
                    }
                }
            },
            Either::Right(event) => {
                let DeviceEvent::PropertyChanged(prop) = event;
                match prop {
                    bluer::DeviceProperty::Connected(false) => {
                        tracing::warn!("device disconnected");
                        stream.clear_events_stream();
                        bluetooth = None;
                        *props.conn.write() = ConnectionState::Disconnected;
                    }
                    _ => (),
                }
            }
        }
    }
}

fn root() -> Element {
    rsx! {
        // this only works on master, requires https://github.com/DioxusLabs/dioxus/pull/2635
        //head::Link { rel: "stylesheet", src: asset!(file("./assets/style.css")) },
        style { {include_str!("../assets/style.css")} },
        app_root { },
    }
}

fn app_root() -> Element {
    let props = use_context_provider(|| AppProps::new());
    let bluetooth = use_coroutine(|rx| bluetooth_handling_service_thingy(rx, props));
    let _ = use_coroutine(|rx| bluetooth_timeout_service_thingy(rx, bluetooth));

    let conn = props.conn.read();
    match *conn {
        ConnectionState::Connected => {
            rsx! { input_rendering_stuff { } }
        }
        ConnectionState::Connecting => {
            bluetooth.send(BluetoothServiceSignal::StartScan);
            rsx! { "connecting..." }
        }
        ConnectionState::Disconnected => {
            rsx! {
                "disconnected"
                button {
                    onclick: move |_ev| {
                        let mut props = props;
                        *props.conn.write() = ConnectionState::Connecting;
                    },
                    "connect"
                }
            }
        }
    }
}

#[component]
fn input_rendering_stuff() -> Element {
    rsx! {
        h1 { "⛧-440729 visor control interface" },
        render_brightness { },
        render_display_ui { },
    }
}

#[component]
fn render_brightness() -> Element {
    let sender = use_context::<Coroutine<BluetoothServiceSignalWithTimeout>>();
    let mut props = use_context::<AppProps>();
    rsx! {
        div {
            display: "flex",
            flex_direction: "row",
            align_items: "center",
            label { r#for: "brightness", "brightness" },
            input {
                id: "brightness", r#type: "range",
                min: visor_common::BRIGHTNESS_MIN as i64, max: visor_common::BRIGHTNESS_MAX as i64, step: 1,
                value: *props.brightness.read() as i64,
                // oninput is called immediately when sliding the slider, so use that for updating the signal
                oninput: move |ev: Event<FormData>| {
                    tracing::trace!("brightness slider oninput");
                    *props.brightness.write() = ev.data().parsed().unwrap();
                    // mobile doesn't send onchange events at all????
                    // so in this case, we just send events with a timeout...
                    sender.send(BluetoothServiceSignalWithTimeout::SetBrightness(ev.data().parsed().unwrap()));
                },
                // onchange is called only when releasing the slider, which would be good for sending bluetooth messages,
                // but also this only works on desktop, so it's useless
                onchange: move |_ev: Event<FormData>| {
                    tracing::trace!("brightness slider onchange");
                }
            },
            "{props.brightness}"
        }
    }
}

#[component]
fn render_display_ui() -> Element {
    rsx! {
        div {
            display: "flex",
            flex_direction: "column",
            h2 { "expr" }
            for expr in Expression::iter() {
                render_expression_button { expr }
            }
            h2 { "anim" }
            for anim in Animation::iter() {
                render_animation_button { anim }
            }
        },
    }
}

#[component]
fn render_expression_button(expr: Expression) -> Element {
    let sender = use_context::<Coroutine<BluetoothServiceSignal>>();
    let name: &'static str = expr.into();
    rsx! {
        button {
            onclick: move |_ev| {
                tracing::trace!("expr button {} onclick", name);
                sender.send(BluetoothServiceSignal::SetDisplay(DisplayMessage::Expression(expr)));
            },
            "{name}"
        },
    }
}

#[component]
fn render_animation_button(anim: Animation) -> Element {
    let sender = use_context::<Coroutine<BluetoothServiceSignal>>();
    let name: &'static str = anim.into();
    rsx! {
        button {
            onclick: move |_ev| {
                tracing::trace!("anim button {} onclick", name);
                sender.send(BluetoothServiceSignal::SetDisplay(DisplayMessage::Animation(anim)));
            },
            "{name}"
        },
    }
}
