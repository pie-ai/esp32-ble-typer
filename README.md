# esp32-ble-typer

ESP32 firmware (Rust, esp-idf-svc + esp32-nimble) that opens a WPA2 Wi-Fi access point,
serves a minimal web UI (d14n style, embedded offline) and types pasted text as a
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
   - the **serial port** (picked automatically if there is only one),
   - the **Wi-Fi password**: keep the current one, generate a random one, or type your own
     (stored in the gitignored `wifi_pass.txt`),
   - the **device name** (Wi-Fi SSID and Bluetooth name, default `BLE-Typer`),
   - whether to **reset to factory state** (erases password changes, pairings and device settings).
4. At the end it prints SSID, password and the address of the web UI (`http://typer.local`).

A password changed in the web UI and all pairings survive normal flashing. To make a new baked-in
password effective, choose the factory reset in the script or hold BOOT for 5 s while powering on.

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
```

The first build downloads ESP-IDF v5.5.5 and its tools into `.embuild/`.
`libc` is pinned to 0.2.191 in `Cargo.lock`: 0.2.192 removed `flock` for espidf, which breaks
the libc checks of `esp-idf-sys` 0.39.0.
