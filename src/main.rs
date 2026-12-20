mod ble_kbd;
mod settings;
mod typer;
mod web;
mod wifi;

use std::{
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use esp_idf_svc::{
    eventloop::EspSystemEventLoop,
    hal::{gpio::{PinDriver, Pull}, peripherals::Peripherals},
    nvs::EspDefaultNvsPartition,
};

use ble_kbd::{BleEvent, Keyboard};
use settings::Settings;
use typer::Typer;

/// How long BOOT must be held at power-up to restore the baked-in Wi-Fi password.
const RESET_HOLD: Duration = Duration::from_secs(5);

fn log_heap() {
    use esp_idf_svc::sys::{esp_get_free_heap_size, heap_caps_get_largest_free_block, MALLOC_CAP_8BIT};
    let (free, largest) = unsafe { (esp_get_free_heap_size(), heap_caps_get_largest_free_block(MALLOC_CAP_8BIT)) };
    log::info!("heap: {} KB free, largest block {} KB", free / 1024, largest / 1024);
}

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

    let (tx, rx) = mpsc::channel();
    let keyboard = Arc::new(Keyboard::new(wifi::SSID, settings.target(), tx)?);
    let typer = Typer::new(keyboard.clone())?;
    let settings = Arc::new(Mutex::new(settings));
    let _http = web::start(keyboard.clone(), typer, settings.clone())?;
    log::info!("ready: http://{} / http://{}.local", wifi::AP_IP, wifi::HOSTNAME);
    log_heap();

    // Persist what the BLE callbacks report (NVS access stays on this thread).
    for event in rx {
        let s = settings.lock().unwrap();
        let result = match event {
            BleEvent::Paired(id) => {
                let n = keyboard.known().len();
                let mut meta = s.device(&id);
                if meta.name.is_empty() {
                    meta.name = format!("Gerät {n}");
                }
                s.set_device(&id, &meta).and_then(|_| s.set_target(Some(&id)))
            }
            BleEvent::Name(id, name) => {
                let mut meta = s.device(&id);
                // Only replace the generated fallback name, never a user-given one.
                if meta.name.is_empty() || meta.name.starts_with("Gerät ") {
                    meta.name = name;
                }
                s.set_device(&id, &meta)
            }
        };
        if let Err(e) = result {
            log::error!("saving settings failed: {e}");
        }
    }
    Ok(())
}
