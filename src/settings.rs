//! Persistent settings stored in the default NVS partition.

use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};

const NAMESPACE: &str = "typer";
const KEY_WIFI_PASS: &str = "wifi_pass";

/// Password baked in at build time (see build.rs).
pub const DEFAULT_WIFI_PASS: &str = env!("WIFI_PASS");

pub struct Settings {
    nvs: EspNvs<NvsDefault>,
}

impl Settings {
    pub fn new(partition: EspDefaultNvsPartition) -> anyhow::Result<Self> {
        Ok(Self { nvs: EspNvs::new(partition, NAMESPACE, true)? })
    }

    /// Wi-Fi password: the one changed via the web UI, otherwise the baked-in default.
    pub fn wifi_pass(&self) -> String {
        let mut buf = [0u8; 65];
        match self.nvs.get_str(KEY_WIFI_PASS, &mut buf) {
            Ok(Some(p)) => p.to_string(),
            _ => DEFAULT_WIFI_PASS.to_string(),
        }
    }

    pub fn set_wifi_pass(&self, pass: &str) -> anyhow::Result<()> {
        Ok(self.nvs.set_str(KEY_WIFI_PASS, pass)?)
    }

    /// Drops the stored password so the baked-in default applies again.
    pub fn reset_wifi_pass(&self) -> anyhow::Result<()> {
        self.nvs.remove(KEY_WIFI_PASS)?;
        Ok(())
    }
}
