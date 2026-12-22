//! Persistent settings stored in the default NVS partition.

use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};

const NAMESPACE: &str = "typer";
const KEY_WIFI_PASS: &str = "wifi_pass";
const KEY_TARGET: &str = "target";
const KEY_STA_SSID: &str = "sta_ssid";
const KEY_STA_PASS: &str = "sta_pass";

/// Password baked in at build time (see build.rs).
pub const DEFAULT_WIFI_PASS: &str = env!("WIFI_PASS");
/// Home Wi-Fi baked in at build time (see build.rs); empty SSID = none.
const DEFAULT_STA_SSID: &str = env!("HOME_SSID");
const DEFAULT_STA_PASS: &str = env!("HOME_PASS");

/// BLE identity address of a bonded device (big-endian bytes).
pub type DeviceId = [u8; 6];

/// Device that receives the typed text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Ble(DeviceId),
    /// The host on the native USB port (ESP32-S3 only).
    Usb,
}

/// Id of the USB target in the web API and in NVS (BLE devices use 12 hex digits).
pub const USB_ID: &str = "usb";

impl Target {
    pub fn to_id(self) -> String {
        match self {
            Target::Ble(id) => id_to_hex(&id),
            Target::Usb => USB_ID.to_string(),
        }
    }

    pub fn from_id(s: &str) -> Option<Self> {
        if s == USB_ID {
            Some(Target::Usb)
        } else {
            id_from_hex(s).map(Target::Ble)
        }
    }
}

/// Per-device metadata. The list of devices itself comes from the NimBLE bond store.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceMeta {
    pub name: String,
    /// Index into the target OS list (see layout module); 0 = Windows.
    pub os: u8,
    /// Typing speed level: 0 = slow, 1 = normal, 2 = fast.
    pub tempo: u8,
}

impl Default for DeviceMeta {
    fn default() -> Self {
        Self { name: String::new(), os: 0, tempo: 1 }
    }
}

pub fn id_to_hex(id: &DeviceId) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn id_from_hex(s: &str) -> Option<DeviceId> {
    if s.len() != 12 {
        return None;
    }
    let mut id = [0u8; 6];
    for (i, b) in id.iter_mut().enumerate() {
        *b = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(id)
}

pub struct Settings {
    nvs: EspNvs<NvsDefault>,
}

impl Settings {
    pub fn new(partition: EspDefaultNvsPartition) -> anyhow::Result<Self> {
        Ok(Self { nvs: EspNvs::new(partition, NAMESPACE, true)? })
    }

    fn get(&self, key: &str) -> Option<String> {
        let mut buf = [0u8; 128];
        self.nvs.get_str(key, &mut buf).ok().flatten().map(str::to_string)
    }

    /// Device password (access point + web UI login): the one changed via the web UI, otherwise the
    /// baked-in default.
    pub fn wifi_pass(&self) -> String {
        self.get(KEY_WIFI_PASS).unwrap_or_else(|| DEFAULT_WIFI_PASS.to_string())
    }

    pub fn set_wifi_pass(&self, pass: &str) -> anyhow::Result<()> {
        Ok(self.nvs.set_str(KEY_WIFI_PASS, pass)?)
    }

    /// Home Wi-Fi (SSID, password) to join: the one set via the web UI, otherwise the baked-in one.
    /// None when no SSID is configured.
    pub fn sta(&self) -> Option<(String, String)> {
        let (ssid, pass) = match self.get(KEY_STA_SSID) {
            Some(ssid) => (ssid, self.get(KEY_STA_PASS).unwrap_or_default()),
            None => (DEFAULT_STA_SSID.to_string(), DEFAULT_STA_PASS.to_string()),
        };
        (!ssid.is_empty()).then_some((ssid, pass))
    }

    /// Stores the home Wi-Fi; an empty SSID disables it (access point only).
    pub fn set_sta(&self, ssid: &str, pass: &str) -> anyhow::Result<()> {
        self.nvs.set_str(KEY_STA_SSID, ssid)?;
        self.nvs.set_str(KEY_STA_PASS, pass)?;
        Ok(())
    }

    /// Drops the device password and home Wi-Fi set via the web UI, so the baked-in defaults apply.
    pub fn reset_network(&self) -> anyhow::Result<()> {
        self.nvs.remove(KEY_WIFI_PASS)?;
        self.nvs.remove(KEY_STA_SSID)?;
        self.nvs.remove(KEY_STA_PASS)?;
        Ok(())
    }

    pub fn target(&self) -> Option<Target> {
        self.get(KEY_TARGET).as_deref().and_then(Target::from_id)
    }

    pub fn set_target(&self, target: Option<Target>) -> anyhow::Result<()> {
        match target {
            Some(t) => self.nvs.set_str(KEY_TARGET, &t.to_id())?,
            None => {
                self.nvs.remove(KEY_TARGET)?;
            }
        }
        Ok(())
    }

    /// Stored as "os,tempo,name" under key "d<target id>" (NVS keys are limited to 15 chars).
    pub fn device(&self, target: Target) -> DeviceMeta {
        let Some(raw) = self.get(&format!("d{}", target.to_id())) else {
            return match target {
                Target::Usb => DeviceMeta { name: "USB".into(), ..Default::default() },
                Target::Ble(_) => DeviceMeta::default(),
            };
        };
        let mut parts = raw.splitn(3, ',');
        DeviceMeta {
            os: parts.next().and_then(|s| s.parse().ok()).unwrap_or(0),
            tempo: parts.next().and_then(|s| s.parse().ok()).unwrap_or(1),
            name: parts.next().unwrap_or_default().to_string(),
        }
    }

    pub fn set_device(&self, target: Target, meta: &DeviceMeta) -> anyhow::Result<()> {
        let name: String = meta.name.chars().take(40).collect();
        let value = format!("{},{},{}", meta.os, meta.tempo, name);
        Ok(self.nvs.set_str(&format!("d{}", target.to_id()), &value)?)
    }

    pub fn remove_device(&self, id: &DeviceId) -> anyhow::Result<()> {
        self.nvs.remove(&format!("d{}", id_to_hex(id)))?;
        Ok(())
    }
}
