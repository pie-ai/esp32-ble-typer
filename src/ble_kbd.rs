//! BLE HID keyboard (NimBLE) with a pairing window and a single active target device.
//!
//! Access control: new bonds are only accepted while the pairing window is open. Bonded devices
//! other than the active target are disconnected once their link is encrypted (only then is their
//! identity address known, as hosts usually connect with resolvable private addresses).

use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{mpsc::Sender, Arc, Mutex as StdMutex},
    thread,
    time::{Duration, Instant},
};

use esp32_nimble::{
    enums::{AuthReq, SecurityIOCap},
    hid::*,
    utilities::mutex::Mutex,
    BLEAddress, BLEAdvertisementData, BLECharacteristic, BLEDevice, BLEHIDDevice,
};
use esp_idf_svc::sys;

use crate::settings::DeviceId;

/// Must not be named `REPORT_ID`: that would shadow the HID item tag from `esp32_nimble::hid`.
const KEYBOARD_ID: u8 = 0x01;
/// Connections that are not the accepted target are dropped after this time.
const UNACCEPTED_TIMEOUT: Duration = Duration::from_secs(20);
pub const PAIRING_WINDOW: Duration = Duration::from_secs(60);

const REPORT_MAP: &[u8] = hid!(
    (USAGE_PAGE, 0x01),       // Generic Desktop
    (USAGE, 0x06),            // Keyboard
    (COLLECTION, 0x01),       // Application
    (REPORT_ID, KEYBOARD_ID),
    (USAGE_PAGE, 0x07),       //   Keyboard/Keypad: 8 modifier bits
    (USAGE_MINIMUM, 0xE0),
    (USAGE_MAXIMUM, 0xE7),
    (LOGICAL_MINIMUM, 0x00),
    (LOGICAL_MAXIMUM, 0x01),
    (REPORT_SIZE, 0x01),
    (REPORT_COUNT, 0x08),
    (HIDINPUT, 0x02),
    (REPORT_COUNT, 0x01),     //   reserved byte
    (REPORT_SIZE, 0x08),
    (HIDINPUT, 0x01),
    (REPORT_COUNT, 0x05),     //   LEDs (output)
    (REPORT_SIZE, 0x01),
    (USAGE_PAGE, 0x08),
    (USAGE_MINIMUM, 0x01),
    (USAGE_MAXIMUM, 0x05),
    (HIDOUTPUT, 0x02),
    (REPORT_COUNT, 0x01),     //   LED padding
    (REPORT_SIZE, 0x03),
    (HIDOUTPUT, 0x01),
    (REPORT_COUNT, 0x06),     //   6 key slots
    (REPORT_SIZE, 0x08),
    (LOGICAL_MINIMUM, 0x00),
    (LOGICAL_MAXIMUM, 0x65),
    (USAGE_PAGE, 0x07),
    (USAGE_MINIMUM, 0x00),
    (USAGE_MAXIMUM, 0x65),
    (HIDINPUT, 0x00),
    (END_COLLECTION),
);

/// Events for the main loop (which owns the NVS settings).
pub enum BleEvent {
    /// A new device was bonded during the pairing window; it becomes the active target.
    Paired(DeviceId),
    /// GAP device name read from a newly paired peer.
    Name(DeviceId, String),
}

#[derive(Default)]
struct State {
    pair_until: Option<Instant>,
    target: Option<DeviceId>,
    known: Vec<DeviceId>,
    /// Connection handle of the accepted target, if connected.
    active: Option<u16>,
    /// Connect time of every connection, to time out unaccepted ones.
    conns: HashMap<u16, Instant>,
}

pub struct Keyboard {
    input: Arc<Mutex<BLECharacteristic>>,
    state: Arc<StdMutex<State>>,
}

fn id_of(addr: &BLEAddress) -> DeviceId {
    addr.as_be_bytes()
}

fn find_bond(id: &DeviceId) -> Option<BLEAddress> {
    BLEDevice::take().bonded_addresses().ok()?.into_iter().find(|a| id_of(a) == *id)
}

impl Keyboard {
    pub fn new(name: &str, target: Option<DeviceId>, events: Sender<BleEvent>) -> anyhow::Result<Self> {
        let device = BLEDevice::take();
        BLEDevice::set_device_name(name)?;
        device
            .security()
            .set_auth(AuthReq::Bond | AuthReq::Sc)
            .set_io_cap(SecurityIOCap::NoInputNoOutput)
            .resolve_rpa();

        let known: Vec<DeviceId> = device.bonded_addresses()?.iter().map(id_of).collect();
        log::info!("BLE: {} bonded device(s)", known.len());
        let state = Arc::new(StdMutex::new(State { target, known, ..Default::default() }));

        let server = device.get_server();
        server.advertise_on_disconnect(true);

        let st = state.clone();
        server.on_connect(move |_server, desc| {
            log::info!("BLE: connect {} (handle {})", desc.address(), desc.conn_handle());
            st.lock().unwrap().conns.insert(desc.conn_handle(), Instant::now());
            // Ask the host to pair/encrypt right away; BlueZ (Linux, Sailfish OS) does not start
            // pairing by itself and would otherwise be dropped as unaccepted.
            let rc = unsafe { sys::ble_gap_security_initiate(desc.conn_handle()) };
            if rc != 0 {
                log::warn!("BLE: security request failed (rc {rc})");
            }
            // Keep advertising so the target can still connect while another device holds a slot.
            let _ = BLEDevice::take().get_advertising().lock().start();
        });

        let st = state.clone();
        server.on_disconnect(move |desc, reason| {
            log::info!("BLE: disconnect {} ({reason:?})", desc.address());
            let mut s = st.lock().unwrap();
            s.conns.remove(&desc.conn_handle());
            if s.active == Some(desc.conn_handle()) {
                s.active = None;
            }
        });

        let st = state.clone();
        server.on_authentication_complete(move |server, desc, result| {
            let handle = desc.conn_handle();
            if let Err(e) = result {
                log::warn!("BLE: authentication failed: {e:?}");
                let _ = server.disconnect(handle);
                return;
            }
            let id = id_of(&desc.id_address());
            let mut s = st.lock().unwrap();
            if s.known.contains(&id) {
                if s.target == Some(id) {
                    log::info!("BLE: target {} accepted", desc.id_address());
                    s.active = Some(handle);
                } else {
                    log::info!("BLE: {} is not the active target, disconnecting", desc.id_address());
                    let _ = server.disconnect(handle);
                }
            } else if s.pair_until.is_some_and(|t| Instant::now() < t) && desc.bonded() {
                log::info!("BLE: new device {} paired", desc.id_address());
                s.pair_until = None; // one device per window
                s.known.push(id);
                s.target = Some(id);
                s.active = Some(handle);
                let _ = events.send(BleEvent::Paired(id));
                read_peer_name(handle, id, events.clone());
            } else {
                log::warn!("BLE: pairing outside the pairing window refused ({})", desc.id_address());
                let _ = BLEDevice::take().delete_bond(&desc.id_address());
                let _ = server.disconnect(handle);
            }
        });

        let mut hid = BLEHIDDevice::new(server);
        let input = hid.input_report(KEYBOARD_ID);
        let _leds = hid.output_report(KEYBOARD_ID);
        hid.manufacturer("d14n");
        hid.pnp(0x02, 0xe502, 0xa111, 0x0210);
        hid.hid_info(0x00, 0x01);
        hid.report_map(REPORT_MAP);
        hid.set_battery_level(100);

        let advertising = device.get_advertising();
        advertising.lock().scan_response(false).set_data(
            BLEAdvertisementData::new()
                .name(name)
                .appearance(0x03C1) // HID keyboard
                .add_service_uuid(hid.hid_service().lock().uuid()),
        )?;
        advertising.lock().start()?;

        // Drop connections that never became the accepted target (e.g. no pairing attempt).
        let st = state.clone();
        thread::Builder::new().name("ble-watch".into()).stack_size(4096).spawn(move || loop {
            thread::sleep(Duration::from_secs(2));
            let stale: Vec<u16> = {
                let s = st.lock().unwrap();
                // While the pairing window is open, give the user time to confirm on the host.
                let pairing = s.pair_until.is_some_and(|t| Instant::now() < t);
                s.conns
                    .iter()
                    .filter(|(h, t)| !pairing && s.active != Some(**h) && t.elapsed() > UNACCEPTED_TIMEOUT)
                    .map(|(h, _)| *h)
                    .collect()
            };
            for h in stale {
                log::info!("BLE: dropping unaccepted connection {h}");
                let _ = BLEDevice::take().get_server().disconnect(h);
            }
        })?;

        Ok(Self { input, state })
    }

    /// True when the active target is connected with an encrypted link.
    pub fn ready(&self) -> bool {
        self.state.lock().unwrap().active.is_some()
    }

    pub fn known(&self) -> Vec<DeviceId> {
        self.state.lock().unwrap().known.clone()
    }

    pub fn target(&self) -> Option<DeviceId> {
        self.state.lock().unwrap().target
    }

    /// Remaining pairing window, if open.
    pub fn pairing_left(&self) -> Option<Duration> {
        let until = self.state.lock().unwrap().pair_until?;
        until.checked_duration_since(Instant::now())
    }

    pub fn open_pairing(&self) {
        self.state.lock().unwrap().pair_until = Some(Instant::now() + PAIRING_WINDOW);
        let _ = BLEDevice::take().get_advertising().lock().start();
        log::info!("BLE: pairing window open for {}s", PAIRING_WINDOW.as_secs());
    }

    /// Switches the active target; the current connection is dropped.
    pub fn set_target(&self, id: Option<DeviceId>) {
        let active = {
            let mut s = self.state.lock().unwrap();
            s.target = id;
            s.active.take()
        };
        if let Some(h) = active {
            let _ = BLEDevice::take().get_server().disconnect(h);
        }
    }

    /// Forgets a device: bond, and target if it was the target.
    pub fn remove(&self, id: &DeviceId) {
        let was_target = {
            let mut s = self.state.lock().unwrap();
            s.known.retain(|k| k != id);
            s.target == Some(*id)
        };
        if was_target {
            self.set_target(None);
        }
        if let Some(addr) = find_bond(id) {
            let _ = BLEDevice::take().delete_bond(&addr);
        }
    }

    pub fn remove_all(&self) {
        self.set_target(None);
        self.state.lock().unwrap().known.clear();
        let _ = BLEDevice::take().delete_all_bonds();
    }

    /// Sends one HID report: modifier bits + one key usage (0 = none).
    pub fn report(&self, modifiers: u8, key: u8) {
        let report = [modifiers, 0, key, 0, 0, 0, 0, 0];
        self.input.lock().set_value(&report).notify();
    }
}

/// Reads the peer's GAP Device Name (0x2A00) over the existing connection and reports it.
fn read_peer_name(conn: u16, id: DeviceId, events: Sender<BleEvent>) {
    struct Ctx {
        id: DeviceId,
        events: Sender<BleEvent>,
        done: bool,
    }

    unsafe extern "C" fn on_read(
        _conn: u16,
        error: *const sys::ble_gatt_error,
        attr: *mut sys::ble_gatt_attr,
        arg: *mut c_void,
    ) -> i32 {
        let ctx = &mut *(arg as *mut Ctx);
        if (*error).status == 0 && !attr.is_null() && !ctx.done {
            let mut buf = [0u8; 64];
            let mut len: u16 = 0;
            if sys::ble_hs_mbuf_to_flat((*attr).om, buf.as_mut_ptr() as _, buf.len() as u16, &mut len) == 0 {
                let name = String::from_utf8_lossy(&buf[..len as usize]).trim().to_string();
                if !name.is_empty() {
                    let _ = ctx.events.send(BleEvent::Name(ctx.id, name));
                }
            }
            ctx.done = true;
            return 0;
        }
        // Any non-zero status (including BLE_HS_EDONE) ends the procedure.
        drop(Box::from_raw(arg as *mut Ctx));
        0
    }

    let uuid = sys::ble_uuid16_t { u: sys::ble_uuid_t { type_: sys::BLE_UUID_TYPE_16 as u8 }, value: 0x2A00 };
    let ctx = Box::into_raw(Box::new(Ctx { id, events, done: false }));
    let rc = unsafe {
        sys::ble_gattc_read_by_uuid(conn, 1, 0xffff, &uuid.u, Some(on_read), ctx as *mut c_void)
    };
    if rc != 0 {
        log::warn!("BLE: cannot read peer name (rc {rc})");
        drop(unsafe { Box::from_raw(ctx) });
    }
}
