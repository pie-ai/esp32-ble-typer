mod ble_kbd;
mod output;
mod settings;
mod typer;
#[cfg(esp32s3)]
mod usb_kbd;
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
use output::Output;
use settings::{Settings, Target};
use typer::Typer;

/// How long BOOT must be held at power-up to reset the device password and home Wi-Fi.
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
    log::info!("BLE-Typer firmware {}", env!("CARGO_PKG_VERSION"));

    let peripherals = Peripherals::take()?;
    let sysloop = EspSystemEventLoop::take()?;
    let nvs = EspDefaultNvsPartition::take()?;
    let settings = Settings::new(nvs.clone())?;

    // Emergency reset: BOOT button (GPIO0, active low) held for RESET_HOLD at start-up.
    {
        let boot = PinDriver::input(peripherals.pins.gpio0, Pull::Up)?;
        if boot.is_low() {
            log::warn!("BOOT pressed - keep holding for {}s to reset password and home Wi-Fi", RESET_HOLD.as_secs());
            let start = Instant::now();
            while boot.is_low() && start.elapsed() < RESET_HOLD {
                thread::sleep(Duration::from_millis(50));
            }
            if start.elapsed() >= RESET_HOLD {
                settings.reset_network()?;
                log::warn!("password and home Wi-Fi reset, a new password follows");
            }
        }
    }

    let password = settings.wifi_pass()?;
    // Read by `deploy.sh password`: the serial port requires physical access to the device.
    log::warn!("DEVICE-PASSWORD: {password}");
    let network = wifi::start(peripherals.modem, sysloop, nvs, &password, settings.sta())?;
    let _mdns = wifi::start_mdns()?;

    let (tx, rx) = mpsc::channel();
    #[cfg(esp32s3)]
    usb_kbd::start()?;
    let target = settings.target();
    let ble_target = match target {
        Some(Target::Ble(id)) => Some(id),
        _ => None,
    };
    let keyboard = Arc::new(Keyboard::new(wifi::SSID, ble_target, tx)?);
    let output = Arc::new(Output::new(keyboard.clone(), target));
    let typer = Typer::new(output.clone())?;
    let settings = Arc::new(Mutex::new(settings));
    let ip = match &network.net {
        wifi::Net::Sta { ip, .. } => *ip,
        wifi::Net::Ap { .. } => wifi::AP_IP,
    };
    let _http = web::start(keyboard.clone(), output.clone(), typer, settings.clone(), network.net.clone(), password)?;
    log::info!("ready: http://{ip} / http://{}.local", wifi::HOSTNAME);
    log_heap();

    // Persist what the BLE callbacks report (NVS access stays on this thread).
    for event in rx {
        let s = settings.lock().unwrap();
        let result = match event {
            BleEvent::Paired(id) => {
                let n = keyboard.known().len();
                let mut meta = s.device(Target::Ble(id));
                if meta.name.is_empty() {
                    meta.name = format!("Gerät {n}");
                }
                output.ble_paired();
                s.set_device(Target::Ble(id), &meta).and_then(|_| s.set_target(Some(Target::Ble(id))))
            }
            BleEvent::Name(id, name) => {
                let mut meta = s.device(Target::Ble(id));
                // Only replace the generated fallback name, never a user-given one.
                if meta.name.is_empty() || meta.name.starts_with("Gerät ") {
                    meta.name = name;
                }
                s.set_device(Target::Ble(id), &meta)
            }
        };
        if let Err(e) = result {
            log::error!("saving settings failed: {e}");
        }
    }
    Ok(())
}
