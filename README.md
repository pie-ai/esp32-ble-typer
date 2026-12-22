# esp32-ble-typer

ESP32 firmware (Rust, esp-idf-svc + esp32-nimble) that joins your home Wi-Fi (or opens its own WPA2
access point as a fallback), serves a password-protected minimal web UI (d14n style, embedded offline) and types pasted text as a
Bluetooth LE HID keyboard (German QWERTZ layout) on a selected paired device.

Status: hello world runs on the board; feature implementation follows `plan.md`. See `LOGBOOK.md`.

## Hardware

Classic ESP32 (rev v1.0, 4 MB flash) with a CP2104 USB-UART bridge, port `/dev/cu.usbserial-01D7DAA7`.

## Build & flash (step by step)

1. Plug the ESP32 in with a USB **data** cable.
2. Run:
   ```bash
   ./flash.sh             # or: ./flash.sh --monitor   (serial log afterwards, quit with Ctrl+C)
   ```
3. The script asks for:
   - the **serial port** (picked automatically if there is only one); the board type (ESP32 or
     ESP32-S3) is detected from the chip. On the ESP32-S3 use the socket labelled **COM**/**UART**,
   - the **device password** (own access point + web UI login): keep the current one, generate a
     random one, or type your own (stored in the gitignored `wifi_pass.txt`),
   - the optional **home Wi-Fi** (SSID + password, stored in the gitignored `home_wifi.txt`),
   - the **device name** (Wi-Fi SSID and Bluetooth name, default `BLE-Typer`),
   - whether to **reset to factory state** (erases password changes, pairings and device settings).
4. At the end it prints the password and the address of the web UI (`http://typer.local`).

One-time tool setup (the script tells you if something is missing):
```bash
cargo install espup ldproxy
cargo install espflash --version 4.5.0 --locked
espup install --targets esp32
```

Manual build without the script:
```bash
. ~/export-esp.sh          # once per terminal (espup environment)
cargo build --release
cargo run --release        # flash + serial monitor (runner in .cargo/config.toml)
cargo s3                   # build for the ESP32-S3 instead (cargo s3-run: flash + monitor)
```

Board-specific ESP-IDF settings live in `sdkconfig.defaults.esp32` / `sdkconfig.defaults.esp32s3`
(loaded by ESP-IDF on top of the shared `sdkconfig.defaults`). Rust code can use `#[cfg(esp32s3)]`.

The first build downloads ESP-IDF v5.5.5 and its tools into `.embuild/`.
`libc` is pinned to 0.2.191 in `Cargo.lock`: 0.2.192 removed `flock` for espidf, which breaks
the libc checks of `esp-idf-sys` 0.39.0.

## Network and access

- With a home Wi-Fi configured, the device joins it and is reachable as `http://typer.local` (mDNS);
  the serial log also shows its IP address.
- If the home Wi-Fi cannot be joined at start-up, it opens its own access point (SSID = device name,
  `http://192.168.71.1`). With no client on that access point for 5 minutes it restarts and retries
  the home Wi-Fi.
- The web UI asks for the device password; the session cookie lasts 30 days or until the next restart.
  Plain HTTP: someone who can sniff your Wi-Fi traffic could read the password and the typed text.
- Password and home Wi-Fi can be changed in the web UI. These changes and all pairings survive normal
  flashing. To make new baked-in values effective, choose the factory reset in the script or hold
  BOOT for 5 s while powering on (resets password and home Wi-Fi, keeps pairings).
