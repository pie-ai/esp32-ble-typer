use std::{env, fs};

fn main() {
    embuild::espidf::sysenv::output();

    // Baked-in Wi-Fi password: env var WIFI_PASS, otherwise the gitignored file wifi_pass.txt.
    println!("cargo:rerun-if-env-changed=WIFI_PASS");
    println!("cargo:rerun-if-changed=wifi_pass.txt");
    let pass = env::var("WIFI_PASS")
        .ok()
        .or_else(|| fs::read_to_string("wifi_pass.txt").ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if !(8..=63).contains(&pass.len()) || !pass.is_ascii() {
        panic!("WIFI_PASS (or wifi_pass.txt) must be 8..=63 ASCII characters for WPA2");
    }
    println!("cargo:rustc-env=WIFI_PASS={pass}");

    // Device name used for SSID and BLE name; the mDNS host name is fixed to `typer`.
    println!("cargo:rerun-if-env-changed=TYPER_NAME");
    let name = env::var("TYPER_NAME").unwrap_or_else(|_| "BLE-Typer".into());
    if name.is_empty() || name.len() > 29 {
        panic!("TYPER_NAME must be 1..=29 characters");
    }
    println!("cargo:rustc-env=TYPER_NAME={name}");
}
