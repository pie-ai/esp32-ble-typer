use std::env;

fn main() {
    embuild::espidf::sysenv::output();

    // Device name used for SSID and BLE/USB name; the mDNS host name is fixed to `typer`.
    // No secrets are baked in: the device password is generated on first boot (see settings.rs).
    println!("cargo:rerun-if-env-changed=TYPER_NAME");
    let name = env::var("TYPER_NAME").unwrap_or_else(|_| "BLE-Typer".into());
    if name.is_empty() || name.len() > 29 {
        panic!("TYPER_NAME must be 1..=29 characters");
    }
    println!("cargo:rustc-env=TYPER_NAME={name}");
}
