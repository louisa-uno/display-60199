use esp32_nimble::{
    enums::*, uuid128, BLEAdvertisementData, BLECharacteristic, BLEDevice, BLEError,
    NimbleProperties,
};
use visor_common::Expression;

use crate::display::Animation;

const DEVICE_NAME: &str = "440729 visor";
const ADVERTISING_DURATION: i32 = 30_000; // milliseconds

type CharacteristicMutex = std::sync::Arc<esp32_nimble::utilities::mutex::Mutex<BLECharacteristic>>;

#[allow(dead_code)]
pub struct Bluetooth {
    device: &'static mut BLEDevice,
    brightness_characteristic: CharacteristicMutex,
    pub data_rx: std::sync::mpsc::Receiver<BtMessage>,
}

#[derive(Debug, Clone)]
pub enum BtMessage {
    SetBrightness(u8),
    Expression(Expression),
    Awawawa,
    Animation(Animation),
}

impl Bluetooth {
    pub fn setup() -> Result<Self, BLEError> {
        let (tx, rx) = std::sync::mpsc::channel();

        let ble_device = BLEDevice::take();
        BLEDevice::set_device_name(DEVICE_NAME)?;

        for addr in ble_device.bonded_addresses()? {
            log::info!("bonded with: {addr:?}");
        }

        // init security
        ble_device
            .security()
            .set_auth(AuthReq::all())
            .set_passkey(440729)
            .set_io_cap(SecurityIOCap::DisplayOnly)
            .resolve_rpa();
        // set advertising data
        let ble_advertising = ble_device.get_advertising();
        ble_advertising
            .lock()
            .set_data(BLEAdvertisementData::new().name(DEVICE_NAME))?;

        // init server callbacks
        let ble_server = ble_device.get_server();
        ble_server
            .advertise_on_disconnect(false)
            .on_connect(|_server, desc| {
                log::info!("ble client connected: {:?}", desc);
            })
            .on_authentication_complete(|desc, _| {
                log::info!("authentication complete with client {:?}", desc);
            })
            .on_disconnect(|desc, reason| {
                log::info!("ble client disconnected: {:?}, reason: {:?}", desc, reason);
                if let Err(e) = ble_advertising
                    .lock()
                    .start_with_duration(ADVERTISING_DURATION)
                {
                    log::warn!("failed to start ble advertising after disconnect: {e:?}");
                }
            });

        // yup this is the 440729 visor service uuid now
        let service = ble_server.create_service(uuid128!("3dde6590-6f5f-4539-856c-e7a642ed6f25"));
        let char_brightness = service.lock().create_characteristic(
            uuid128!("ce29c55e-46ae-425f-8019-4566291d9d27"),
            NimbleProperties::WRITE
                | NimbleProperties::WRITE_AUTHEN
                | NimbleProperties::WRITE_ENC
                | NimbleProperties::READ,
        );
        {
            let tx = tx.clone();
            char_brightness
                .lock()
                .set_value(&[crate::BRIGHTNESS_DEFAULT])
                .on_write(move |args| {
                    let data = args.recv_data();
                    log::info!("wrote brightness characteristic: {:?}", data);
                    match data.get(0) {
                        Some(b) => {
                            if let Err(e) = tx.send(BtMessage::SetBrightness(*b)) {
                                log::warn!("failed to send bt recv notification: {e:?}");
                            }
                        }
                        _ => {
                            args.reject();
                            return;
                        }
                    }
                });
        }
        let char_display = service.lock().create_characteristic(
            uuid128!("46547e03-79d8-4cce-b828-96d8d78f7d48"),
            NimbleProperties::WRITE | NimbleProperties::WRITE_AUTHEN | NimbleProperties::WRITE_ENC,
        );
        char_display.lock().on_write(move |args| {
            let data = args.recv_data();
            log::info!("wrote display characteristic: {:?}", data);
            // yup... just parsing bytes
            let message = match data.get(0) {
                Some(0) => match data.get(1) {
                    Some(b) => {
                        if let Some(expr) = Expression::from_repr(*b) {
                            Some(BtMessage::Expression(expr))
                        } else {
                            log::warn!("expression index out of range: {b}");
                            None
                        }
                    }
                    None => None,
                },
                Some(1) => Some(BtMessage::Awawawa),
                Some(2) => match data.get(1) {
                    Some(0) => Some(BtMessage::Animation(Animation::Wink)),
                    // TODO: scroll text here or as separate command?
                    _ => None,
                },
                _ => None,
            };
            if let Some(msg) = message {
                if let Err(e) = tx.send(msg) {
                    log::warn!("failed sending notification of received data: {e:?}");
                }
            } else {
                log::warn!("rejecting write of invalid data");
                args.reject();
            }
        });

        ble_advertising
            .lock()
            .start_with_duration(ADVERTISING_DURATION)
            .unwrap();

        Ok(Self {
            device: ble_device,
            brightness_characteristic: char_brightness,
            data_rx: rx,
        })
    }
}
