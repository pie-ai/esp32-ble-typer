//! USB HID keyboard on the native USB port of the ESP32-S3 (TinyUSB via esp_tinyusb).
//!
//! The device is a boot-compatible keyboard without report ID, so its 8-byte input report
//! (modifiers, reserved, 6 keys) is the same as the BLE one.

use std::{
    ffi::c_char,
    thread,
    time::{Duration, Instant},
};

use esp_idf_svc::sys::{self, esp};

/// Longest wait for the host to fetch the previous report before a new one is sent.
const SEND_TIMEOUT: Duration = Duration::from_millis(100);

/// Boot keyboard report map: 8 modifier bits, reserved byte, 5 LED bits (+3 padding), 6 key codes.
const REPORT_MAP: [u8; 65] = [
    0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, // Usage Page (Generic Desktop), Usage (Keyboard), Collection (Application)
    0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81, 0x02, // modifiers
    0x95, 0x01, 0x75, 0x08, 0x81, 0x01, // reserved byte
    0x05, 0x08, 0x19, 0x01, 0x29, 0x05, 0x95, 0x05, 0x75, 0x01, 0x91, 0x02, // LEDs (output)
    0x95, 0x01, 0x75, 0x03, 0x91, 0x01, // LED padding
    0x05, 0x07, 0x19, 0x00, 0x2A, 0xFF, 0x00, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x95, 0x06, 0x75, 0x08, 0x81, 0x00, // keys
    0xC0, // End Collection
];

const CONFIG_LEN: u8 = 9 + 9 + 9 + 7;

/// Configuration descriptor: one HID interface (boot keyboard) with one interrupt IN endpoint.
static CONFIG_DESC: [u8; CONFIG_LEN as usize] = [
    // Configuration: total length, 1 interface, value 1, no string, bus powered, 100 mA
    9, 0x02, CONFIG_LEN, 0, 1, 1, 0, 0x80, 50,
    // Interface 0: 1 endpoint, class HID, subclass boot, protocol keyboard
    9, 0x04, 0, 0, 1, 0x03, 0x01, 0x01, 0,
    // HID descriptor: HID 1.11, 1 report descriptor
    9, 0x21, 0x11, 0x01, 0, 1, 0x22, REPORT_MAP.len() as u8, 0,
    // Endpoint 0x81: interrupt IN, 8 bytes, every 1 ms
    7, 0x05, 0x81, 0x03, 8, 0, 1,
];

/// Starts the USB device stack (default device descriptor of esp_tinyusb with own strings; the
/// serial number comes from the MAC address).
pub fn start() -> anyhow::Result<()> {
    // Language (English), manufacturer, product, serial (NULL = derived from the MAC).
    let strings: &'static [*const c_char; 4] = Box::leak(Box::new([
        c"\x09\x04".as_ptr(),
        c"esp32-ble-typer".as_ptr(),
        concat!(env!("TYPER_NAME"), "\0").as_ptr().cast(),
        std::ptr::null(),
    ]));
    let config = sys::tinyusb_config_t {
        port: sys::tinyusb_port_t_TINYUSB_PORT_FULL_SPEED_0,
        phy: sys::tinyusb_phy_config_t { skip_setup: false, self_powered: false, vbus_monitor_io: -1 },
        task: sys::tinyusb_task_config_t { size: 4096, priority: 5, xCoreID: 1 },
        descriptor: sys::tinyusb_desc_config_t {
            full_speed_config: CONFIG_DESC.as_ptr(),
            string: strings.as_ptr() as *mut *const c_char,
            string_count: strings.len() as i32,
            ..Default::default()
        },
        ..Default::default()
    };
    esp!(unsafe { sys::tinyusb_driver_install(&config) })?;
    log::info!("USB: keyboard started");
    Ok(())
}

/// True while a host has configured the device and it is not suspended.
pub fn ready() -> bool {
    unsafe { sys::tud_mounted() && !sys::tud_suspended() }
}

/// Sends one input report once the previous one has been fetched; dropped if the host goes away
/// or does not poll within `SEND_TIMEOUT`.
pub fn report(modifiers: u8, key: u8) {
    let start = Instant::now();
    while !unsafe { sys::tud_hid_n_ready(0) } {
        if !ready() || start.elapsed() > SEND_TIMEOUT {
            log::warn!("USB: report dropped");
            return;
        }
        thread::sleep(Duration::from_millis(1));
    }
    let keys = [key, 0, 0, 0, 0, 0];
    unsafe { sys::tud_hid_n_keyboard_report(0, 0, modifiers, keys.as_ptr()) };
}

// TinyUSB callbacks (C symbols resolved at link time).

#[no_mangle]
extern "C" fn tud_hid_descriptor_report_cb(_instance: u8) -> *const u8 {
    REPORT_MAP.as_ptr()
}

#[no_mangle]
extern "C" fn tud_hid_get_report_cb(
    _instance: u8,
    _report_id: u8,
    _report_type: sys::hid_report_type_t,
    _buffer: *mut u8,
    _reqlen: u16,
) -> u16 {
    0 // GET_REPORT is not supported (stall)
}

#[no_mangle]
extern "C" fn tud_hid_set_report_cb(
    _instance: u8,
    _report_id: u8,
    _report_type: sys::hid_report_type_t,
    _buffer: *const u8,
    _bufsize: u16,
) {
    // Keyboard LEDs (caps lock etc.) are ignored.
}
