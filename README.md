# esp32-ble-typer

ESP32 firmware (Rust, esp-idf-svc + esp32-nimble) that opens a WPA2 Wi-Fi access point,
serves a minimal web UI (d14n style, embedded offline) and types pasted text as a
Bluetooth LE HID keyboard (German QWERTZ layout) on a selected paired device.

Status: hello world runs on the board; feature implementation follows `plan.md`. See `LOGBOOK.md`.

## Hardware

Classic ESP32 (rev v1.0, 4 MB flash) with a CP2104 USB-UART bridge, port `/dev/cu.usbserial-01D7DAA7`.

## Build & flash

```bash
. ~/export-esp.sh          # once per terminal (espup environment)
cargo build --release
cargo run --release        # flash + serial monitor (runner in .cargo/config.toml)
```

The first build downloads ESP-IDF v5.5.5 and its tools into `.embuild/`.
`libc` is pinned to 0.2.191 in `Cargo.lock`: 0.2.192 removed `flock` for espidf, which breaks
the libc checks of `esp-idf-sys` 0.39.0.
