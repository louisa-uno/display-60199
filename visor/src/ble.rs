use esp32_nimble::{
    enums::*, uuid128, BLEAdvertisementData, BLECharacteristic, BLEDevice, BLEError,
    NimbleProperties,
};
use visor_common::{DisplayMessage, BRIGHTNESS_DEFAULT};

const DEVICE_NAME: &str = "44203 visor";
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
    SetDisplay(DisplayMessage),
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
            .set_passkey(44203)
            .set_io_cap(SecurityIOCap::DisplayOnly)
            .resolve_rpa();
        // set advertising data
        let ble_advertising = ble_device.get_advertising();
        ble_advertising
            .lock()
            .set_data(BLEAdvertisementData::new()
                .name(DEVICE_NAME)
                .add_service_uuid(uuid128!(visor_common::BLE_UUID_VISOR_SERIVCE)))?;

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
        let service = ble_server.create_service(uuid128!(visor_common::BLE_UUID_VISOR_SERIVCE));
        let char_brightness = service.lock().create_characteristic(
            uuid128!(visor_common::BLE_UUID_BRIGHTNESS_CHARACTERISTIC),
            NimbleProperties::WRITE
                | NimbleProperties::WRITE_AUTHEN
                | NimbleProperties::WRITE_ENC
                | NimbleProperties::READ,
        );
        {
            let tx = tx.clone();
            char_brightness
                .lock()
                .set_value(&[BRIGHTNESS_DEFAULT])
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
            uuid128!(visor_common::BLE_UUID_DISPLAY_CHARACTERISTIC),
            NimbleProperties::WRITE | NimbleProperties::WRITE_AUTHEN | NimbleProperties::WRITE_ENC,
        );
        char_display.lock().on_write(move |args| {
            let data = args.recv_data();
            log::info!("wrote display characteristic: {:?}", data);
            if let Some(msg) = DisplayMessage::deserialize(data) {
                if let Err(e) = tx.send(BtMessage::SetDisplay(msg)) {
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
