//! Where key reports go: the active BLE target or the USB host (ESP32-S3 only).

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use crate::{ble_kbd::Keyboard, settings::Target};

#[cfg(esp32s3)]
use crate::usb_kbd as usb;

/// Chips without native USB: the USB target is never available.
#[cfg(not(esp32s3))]
mod usb {
    pub fn ready() -> bool {
        false
    }
    pub fn report(_modifiers: u8, _key: u8) {}
}

/// True when this build has a USB keyboard.
pub const HAS_USB: bool = cfg!(esp32s3);

pub struct Output {
    ble: Arc<Keyboard>,
    /// USB selected as target; the BLE target is then cleared.
    usb: AtomicBool,
}

impl Output {
    pub fn new(ble: Arc<Keyboard>, target: Option<Target>) -> Self {
        Self { ble, usb: AtomicBool::new(HAS_USB && target == Some(Target::Usb)) }
    }

    pub fn target(&self) -> Option<Target> {
        if self.usb.load(Ordering::Relaxed) {
            Some(Target::Usb)
        } else {
            self.ble.target().map(Target::Ble)
        }
    }

    /// Switches the target; a BLE connection to the previous target is dropped.
    pub fn set_target(&self, target: Option<Target>) {
        self.usb.store(target == Some(Target::Usb), Ordering::Relaxed);
        self.ble.set_target(match target {
            Some(Target::Ble(id)) => Some(id),
            _ => None,
        });
    }

    /// A newly paired BLE device has become the BLE target (see `BleEvent::Paired`); it is now also
    /// the overall target, so USB is deselected.
    pub fn ble_paired(&self) {
        self.usb.store(false, Ordering::Relaxed);
    }

    /// True when the target can receive keys.
    pub fn ready(&self) -> bool {
        if self.usb.load(Ordering::Relaxed) {
            usb::ready()
        } else {
            self.ble.ready()
        }
    }

    /// Sends one HID report: modifier bits + one key usage (0 = none).
    pub fn report(&self, modifiers: u8, key: u8) {
        if self.usb.load(Ordering::Relaxed) {
            usb::report(modifiers, key);
        } else {
            self.ble.report(modifiers, key);
        }
    }
}
