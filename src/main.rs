use std::{thread, time::Duration};

fn main() {
    // Required for ESP-IDF runtime patches to be linked in.
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    log::info!("esp32-ble-typer: hello world");
    let mut n: u32 = 0;
    loop {
        log::info!("alive {n}");
        n += 1;
        thread::sleep(Duration::from_secs(2));
    }
}
