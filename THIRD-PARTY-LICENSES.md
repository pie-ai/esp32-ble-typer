# Third-party licenses

The firmware images (`esp32-ble-typer-esp32.elf`, `esp32-ble-typer-esp32s3.elf`) contain the
following third-party components. All of them are permissively licensed; nothing here is copyleft
for the resulting firmware.

## ESP-IDF

ESP-IDF v5.5 (framework, FreeRTOS, lwIP, mbedTLS, Wi-Fi/Bluetooth drivers, bootloader) is compiled
and linked statically. ESP-IDF itself is Apache-2.0; its bundled components carry their own
permissive licenses (e.g. FreeRTOS: MIT, lwIP: BSD-3-Clause, mbedTLS: Apache-2.0). The binary-only
Wi-Fi and Bluetooth libraries are distributed by Espressif under Apache-2.0 as well. Full list:
https://github.com/espressif/esp-idf/blob/v5.5.5/LICENSE and the per-component `LICENSE` files and
`COPYING` notices in the ESP-IDF sources.

## NimBLE (Bluetooth LE host)

Apache NimBLE, as shipped with ESP-IDF (`esp-nimble`): Apache-2.0.
https://github.com/espressif/esp-nimble

## TinyUSB and esp_tinyusb (ESP32-S3 image only)

- TinyUSB: MIT, https://github.com/hathach/tinyusb/blob/master/LICENSE
- `espressif/esp_tinyusb` 3.0.1: Apache-2.0, https://components.espressif.com/components/espressif/esp_tinyusb

## Rust standard library

Rust `std`/`core`/`alloc` (built for the Xtensa targets): MIT OR Apache-2.0.

## Rust dependencies

Licenses as declared by each crate (dependencies of both firmware targets, including those only
used at build time):

| Crate | Version | License |
|---|---|---|
| anyhow | 1.0.105 | MIT OR Apache-2.0 |
| atomic-waker | 1.1.2 | Apache-2.0 OR MIT |
| bitflags | 1.3.2 | MIT/Apache-2.0 |
| bitflags | 2.13.2 | MIT OR Apache-2.0 |
| bstr | 1.14.0 | MIT OR Apache-2.0 |
| build-time | 0.1.3 | MIT |
| byteorder | 1.5.1 | Unlicense OR MIT |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 |
| chrono | 0.4.46 | MIT OR Apache-2.0 |
| compile-fmt | 0.1.0 | MIT OR Apache-2.0 |
| const_format | 0.2.37 | Zlib |
| const_format_proc_macros | 0.2.37 | Zlib |
| critical-section | 1.2.0 | MIT OR Apache-2.0 |
| darling | 0.21.3 | MIT |
| darling_core | 0.21.3 | MIT |
| darling_macro | 0.21.3 | MIT |
| defmt | 1.2.0 | MIT OR Apache-2.0 |
| defmt-macros | 1.2.0 | MIT OR Apache-2.0 |
| defmt-parser | 1.1.0 | MIT OR Apache-2.0 |
| embassy-futures | 0.1.2 | MIT OR Apache-2.0 |
| embassy-sync | 0.8.0 | MIT OR Apache-2.0 |
| embedded-can | 0.4.1 | MIT OR Apache-2.0 |
| embedded-hal | 0.2.7 | MIT OR Apache-2.0 |
| embedded-hal | 1.0.0 | MIT OR Apache-2.0 |
| embedded-hal-async | 1.0.0 | MIT OR Apache-2.0 |
| embedded-hal-nb | 1.0.0 | MIT OR Apache-2.0 |
| embedded-io | 0.7.1 | MIT OR Apache-2.0 |
| embedded-io-async | 0.7.0 | MIT OR Apache-2.0 |
| embedded-svc | 0.29.0 | MIT OR Apache-2.0 |
| enumset | 1.1.15 | MIT/Apache-2.0 |
| enumset_derive | 0.15.1 | MIT/Apache-2.0 |
| equivalent | 1.0.3 | Apache-2.0 OR MIT |
| esp-idf-hal | 0.48.0 | MIT OR Apache-2.0 |
| esp-idf-svc | 0.54.2 | MIT OR Apache-2.0 |
| esp-idf-sys | 0.39.0 | MIT OR Apache-2.0 |
| esp32-nimble | 0.14.0 | Apache-2.0 |
| fnv | 1.0.7 | Apache-2.0 / MIT |
| futures-core | 0.3.34 | MIT OR Apache-2.0 |
| futures-io | 0.3.34 | MIT OR Apache-2.0 |
| futures-sink | 0.3.34 | MIT OR Apache-2.0 |
| hash32 | 0.3.1 | MIT OR Apache-2.0 |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 |
| heapless | 0.9.4 | MIT OR Apache-2.0 |
| heck | 0.5.0 | MIT OR Apache-2.0 |
| iana-time-zone | 0.1.65 | MIT OR Apache-2.0 |
| ident_case | 1.0.1 | MIT/Apache-2.0 |
| indexmap | 2.15.0 | Apache-2.0 OR MIT |
| konst | 0.2.20 | Zlib |
| konst_macro_rules | 0.2.19 | Zlib |
| libc | 0.2.191 | MIT OR Apache-2.0 |
| log | 0.4.35 | MIT OR Apache-2.0 |
| memchr | 2.8.4 | Unlicense OR MIT |
| nb | 0.1.3 | MIT OR Apache-2.0 |
| nb | 1.1.0 | MIT OR Apache-2.0 |
| num-traits | 0.2.19 | MIT OR Apache-2.0 |
| num_enum | 0.7.6 | BSD-3-Clause OR MIT OR Apache-2.0 |
| num_enum_derive | 0.7.6 | BSD-3-Clause OR MIT OR Apache-2.0 |
| once_cell | 1.21.4 | MIT OR Apache-2.0 |
| proc-macro-crate | 3.5.0 | MIT OR Apache-2.0 |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 |
| quote | 1.0.47 | MIT OR Apache-2.0 |
| rustversion | 1.0.23 | MIT OR Apache-2.0 |
| serde | 1.0.230 | MIT OR Apache-2.0 |
| serde_core | 1.0.230 | MIT OR Apache-2.0 |
| serde_derive | 1.0.230 | MIT OR Apache-2.0 |
| stable_deref_trait | 1.2.1 | MIT OR Apache-2.0 |
| strum | 0.27.2 | MIT |
| strum_macros | 0.27.2 | MIT |
| syn | 2.0.119 | MIT OR Apache-2.0 |
| syn | 3.0.10 | MIT OR Apache-2.0 |
| thiserror | 2.0.21 | MIT OR Apache-2.0 |
| thiserror-impl | 2.0.21 | MIT OR Apache-2.0 |
| toml_datetime | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_edit | 0.25.22+spec-1.1.0 | MIT OR Apache-2.0 |
| toml_parser | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 |
| uncased | 0.9.10 | MIT OR Apache-2.0 |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| unicode-xid | 0.2.6 | MIT OR Apache-2.0 |
| uuid | 1.29.3 | Apache-2.0 OR MIT |
| void | 1.0.2 | MIT |
| winnow | 1.0.5 | MIT |
| zerocopy | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT |
| zerocopy-derive | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT |
