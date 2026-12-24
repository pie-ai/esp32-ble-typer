# esp32-ble-typer

ESP32 firmware (Rust, esp-idf-svc + esp32-nimble) that types pasted text on another device as a
keyboard (German QWERTZ layout). It joins your home Wi-Fi (or opens its own WPA2 access point),
serves a password-protected minimal web UI (d14n style, embedded offline), and types as

- a **Bluetooth LE HID keyboard** on a paired device (classic ESP32 and ESP32-S3), or
- a **USB keyboard** on the native USB port (ESP32-S3 only), e.g. for phones without working
  BLE keyboard support.

## Hardware

| Board | Flash/log socket | Keyboard |
|---|---|---|
| Classic ESP32 (4 MB flash) | the only USB socket | Bluetooth |
| ESP32-S3 DevKitC-1 style with two USB-C sockets (N16R8: 16 MB flash, 8 MB PSRAM) | **COM**/**UART** | Bluetooth, or USB via the socket labelled **USB** |

## Deploy (macOS or Linux)

Plug the board in with a USB **data** cable (ESP32-S3: the COM/UART socket) and run:

```bash
./deploy.sh            # downloads the latest release, flashes it, prints password + address
```

The board type is detected automatically. On first start the board generates a random **device
password** and opens its own Wi-Fi access point (SSID `BLE-Typer`). The script prints the password
and these steps:

1. Join the Wi-Fi `BLE-Typer` with the device password.
2. Open `http://192.168.71.1` and log in with the device password.
3. Enter your home Wi-Fi under "Heim-WLAN". The board restarts, joins it and is reachable as
   `http://typer.local` from then on.

Forgot the password? `./deploy.sh password` restarts the board and reads it from the serial log
(this needs the cable, i.e. physical access).

All commands and options: `./deploy.sh help`.

| Command | What it does |
|---|---|
| `./deploy.sh` / `flash` | flash the latest release (`--version v0.2.0` for a specific one, `--local` for the own build from `dist/`, `--erase` for a factory reset first) |
| `./deploy.sh build` | build both firmwares from source into `dist/` (`--chip esp32` or `esp32s3` for one) |
| `./deploy.sh password` | show the device password |
| `./deploy.sh monitor` | serial log (Ctrl+C to quit) |
| `./deploy.sh clean` | delete everything the script and the build created |

Requirements: `bash`, `curl`, `unzip`, `shasum`/`sha256sum`. Nothing is installed globally: the
script downloads `espflash` into `.tools/`. On Linux your user needs access to the serial port
(`sudo usermod -aG dialout "$USER"`, then log in again).

### Building from source

`./deploy.sh build` installs a pinned toolchain (rustup, Rust for Xtensa via espup, ldproxy) into
`.tools/` on first use; ESP-IDF v5.5.5 is downloaded into `.embuild/` by the build. Together about
3 GB and 10–20 minutes the first time. Additionally required: `git`, `python3` with `venv` and a C
compiler (macOS: `xcode-select --install`; Debian/Ubuntu:
`sudo apt install build-essential git python3 python3-venv curl unzip`).

For a clean build from scratch: `./deploy.sh clean && ./deploy.sh build`. Flash the result with
`./deploy.sh flash --local`.

Manual cargo commands (with the toolchain active, e.g. `. .tools/export-esp.sh` plus
`RUSTUP_HOME`/`CARGO_HOME` pointing to `.tools/`, or a global espup installation):

```bash
cargo build --release      # classic ESP32 (default target)
cargo s3                   # ESP32-S3
cargo run --release        # flash + serial monitor (cargo s3-run for the ESP32-S3)
./test-host.sh             # unit tests of the keyboard layout on the host (needs stable Rust)
```

Board-specific ESP-IDF settings live in `sdkconfig.defaults.esp32` / `sdkconfig.defaults.esp32s3`
(loaded by ESP-IDF on top of the shared `sdkconfig.defaults`). Rust code can use `#[cfg(esp32s3)]`.
The USB stack (`espressif/esp_tinyusb`) is pulled in by the wrapper component `components/usb_hid`
only for the ESP32-S3. `libc` is pinned to 0.2.191 in `Cargo.lock`: 0.2.192 removed `flock` for
espidf, which breaks the libc checks of `esp-idf-sys` 0.39.0.

The device name (Wi-Fi SSID, Bluetooth and USB name) defaults to `BLE-Typer`; a local build can
set another one with `TYPER_NAME=MyTyper ./deploy.sh build`.

### Releases

GitHub Actions (`.github/workflows/build.yml`) runs the host tests and `./deploy.sh build` on every
push and pull request. Pushing a tag `v*` (matching `version` in `Cargo.toml`) also publishes a
release with both firmwares and `SHA256SUMS`, which `./deploy.sh` downloads and verifies:

```bash
git tag v0.2.0 && git push origin v0.2.0
```

## Network and access

- With a home Wi-Fi configured, the device joins it and is reachable as `http://typer.local` (mDNS);
  the serial log also shows its IP address.
- If the home Wi-Fi cannot be joined at start-up, it opens its own access point (SSID = device name,
  `http://192.168.71.1`). With no client on that access point for 5 minutes it restarts and retries
  the home Wi-Fi.
- The web UI asks for the device password; the session cookie lasts 30 days or until the next restart.
  Plain HTTP: someone who can sniff your Wi-Fi traffic could read the password and the typed text.
- Password and home Wi-Fi can be changed in the web UI. These settings and all pairings survive
  flashing (except with `--erase`). Holding BOOT for 5 s while powering on resets password and home
  Wi-Fi (a new password is generated, pairings are kept).
- The firmware contains no secrets; the password is generated on the device and printed on its
  serial log at every start.

## Using the USB keyboard (ESP32-S3)

Select "USB" as target device in the web UI and connect the socket labelled USB to the target
(phones need a USB-OTG adapter or a USB-C-to-C cable). Set the target OS of the USB device to match
the host and the host's hardware keyboard layout to German. macOS asks once whether to allow the new
accessory. Unplugging during a job pauses it; "Fortsetzen" continues after plugging in again.

## License

MIT or Apache-2.0, at your option. See [LICENSE-MIT](LICENSE-MIT),
[LICENSE-APACHE](LICENSE-APACHE) and
[THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md).
