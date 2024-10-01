use esp32_nimble::{
    enums::*, uuid128, BLEAdvertisementData, BLECharacteristic, BLEDevice, BLEError,
    NimbleProperties,
};

const DEVICE_NAME: &str = "440729 visor";
const ADVERTISING_DURATION: i32 = 30_000; // milliseconds

type CharacteristicMutex = std::sync::Arc<esp32_nimble::utilities::mutex::Mutex<BLECharacteristic>>;

#[allow(dead_code)]
pub struct Bluetooth {
    device: &'static mut BLEDevice,
    brightness_characteristic: CharacteristicMutex,
}

impl Bluetooth {
    pub fn setup() -> Result<Self, BLEError> {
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
        char_brightness
            .lock()
            .set_value(&[crate::DEFAULT_BRIGHTNESS])
            .on_write(|args| {
                log::info!("wrote brightness characteristic: {:?}", args.recv_data());
            });

        ble_advertising
            .lock()
            .start_with_duration(ADVERTISING_DURATION)
            .unwrap();

        Ok(Self {
            device: ble_device,
            brightness_characteristic: char_brightness,
        })
    }

    pub fn get_brightness(&self) -> Option<u8> {
        let mut guard = self.brightness_characteristic.lock();
        let value = guard.value_mut().value();
        if value.len() != 1 {
            return None;
        }
        Some(value[0])
    }
}
