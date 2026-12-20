mod settings;
mod web;
mod wifi;

use std::{thread, time::{Duration, Instant}};

use esp_idf_svc::{
    eventloop::EspSystemEventLoop,
    hal::{gpio::{PinDriver, Pull}, peripherals::Peripherals},
    nvs::EspDefaultNvsPartition,
};

use settings::Settings;

/// How long BOOT must be held at power-up to restore the baked-in Wi-Fi password.
const RESET_HOLD: Duration = Duration::from_secs(5);

fn main() -> anyhow::Result<()> {
    // Required for ESP-IDF runtime patches to be linked in.
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let sysloop = EspSystemEventLoop::take()?;
    let nvs = EspDefaultNvsPartition::take()?;
    let settings = Settings::new(nvs.clone())?;

    // Emergency reset: BOOT button (GPIO0, active low) held for RESET_HOLD at start-up.
    {
        let boot = PinDriver::input(peripherals.pins.gpio0, Pull::Up)?;
        if boot.is_low() {
            log::warn!("BOOT pressed - keep holding for {}s to reset the Wi-Fi password", RESET_HOLD.as_secs());
            let start = Instant::now();
            while boot.is_low() && start.elapsed() < RESET_HOLD {
                thread::sleep(Duration::from_millis(50));
            }
            if start.elapsed() >= RESET_HOLD {
                settings.reset_wifi_pass()?;
                log::warn!("Wi-Fi password reset to the baked-in default");
            }
        }
    }

    let _wifi = wifi::start_ap(peripherals.modem, sysloop, nvs, &settings.wifi_pass())?;
    let _mdns = wifi::start_mdns()?;
    wifi::spawn_dns()?;
    let _http = web::start()?;
    log::info!("ready: http://{} / http://{}.local", wifi::AP_IP, wifi::HOSTNAME);

    loop {
        thread::sleep(Duration::from_secs(60));
    }
}
