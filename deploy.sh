#!/usr/bin/env bash
# deploy.sh - flash, build and inspect the BLE-Typer firmware (macOS and Linux).
#
# Usage: ./deploy.sh [command] [options]
#
# Commands:
#   flash      (default) Flash the firmware onto the connected board, then show the device password
#              and the web UI address. Takes the latest GitHub release unless --local or --version.
#   build      Build both firmwares (or --chip) from source into dist/. Installs a pinned Rust/ESP
#              toolchain into .tools/ on first use (about 3 GB, 10-20 minutes).
#   password   Show the device password: restarts the board and reads its serial log.
#   monitor    Open the serial log of the board (quit with Ctrl+C).
#   clean      Delete everything this script and the build created: .tools/ dist/ target/ .embuild/
#              (and the libclang symlink ~/.espup/esp-clang that espup creates, if it points there).
#   help       Show this text.
#
# Options:
#   --port PORT      Serial port; default: the only one found, otherwise a selection list.
#   --version TAG    Release to flash, e.g. v0.2.0 (default: latest release).
#   --local          Flash the own build from dist/ instead of a release (run `build` first).
#   --erase          Erase the whole flash before flashing (factory reset: password, home Wi-Fi,
#                    pairings and device settings are lost).
#   --chip CHIP      For `build`: esp32, esp32s3 or all (default: all).
#
# Requirements:
#   flash/password/monitor: bash, curl, unzip, shasum or sha256sum. Nothing else is installed
#     globally; espflash is downloaded into .tools/.
#   build: additionally git, python3 with venv, and a C compiler (macOS: xcode-select --install;
#     Debian/Ubuntu: sudo apt install build-essential git python3 python3-venv curl unzip).
#   Linux: access to the serial port (sudo usermod -aG dialout "$USER", then log in again).
#
# The board: classic ESP32 or ESP32-S3, detected automatically. On the ESP32-S3 connect the socket
# labelled COM/UART for flashing; the socket labelled USB is the USB keyboard.
set -euo pipefail
cd "$(dirname "$0")"
ROOT="$PWD"

# --- Pinned versions ------------------------------------------------------------------------
REPO="${TYPER_REPO:-pie-ai/esp32-ble-typer}" # GitHub repository with the releases
ESPFLASH_VERSION="v4.5.0"
ESPUP_VERSION="v0.19.0"
ESP_TOOLCHAIN_VERSION="1.100.0.0" # Rust for Xtensa, installed by espup
LDPROXY_VERSION="0.3.5"
CHIPS=(esp32 esp32s3)

TOOLS="$ROOT/.tools"
BIN="$TOOLS/bin"
ESPFLASH="$BIN/espflash"

say()  { printf '\n\033[1m%s\033[0m\n' "$*"; }
fail() { printf '\n\033[31mFehler:\033[0m %s\n' "$*" >&2; exit 1; }
need() { command -v "$1" >/dev/null || fail "„$1“ fehlt. $2"; }

usage() { sed -n '2,/^set -euo/p' "$0" | sed '$d; s/^# \{0,1\}//'; }

# --- Options --------------------------------------------------------------------------------
cmd="flash"; port=""; version=""; local_build=0; erase=0; chip_opt="all"
if [[ $# -gt 0 && "$1" != -* ]]; then cmd="$1"; shift; fi
while [[ $# -gt 0 ]]; do
  case "$1" in
    --port)    port="${2:?--port braucht einen Wert}"; shift 2 ;;
    --version) version="${2:?--version braucht einen Wert}"; shift 2 ;;
    --local)   local_build=1; shift ;;
    --erase)   erase=1; shift ;;
    --chip)    chip_opt="${2:?--chip braucht einen Wert}"; shift 2 ;;
    -h|--help) cmd="help"; shift ;;
    *) fail "Unbekannte Option „$1“ (siehe ./deploy.sh help)" ;;
  esac
done

# --- Platform -------------------------------------------------------------------------------
# Rust target triple of this computer, used for the tool downloads.
host_triple() {
  local os arch
  case "$(uname -s)" in
    Darwin) os="apple-darwin" ;;
    Linux)  os="unknown-linux-gnu" ;;
    *) fail "Nur macOS und Linux werden unterstützt." ;;
  esac
  case "$(uname -m)" in
    arm64|aarch64) arch="aarch64" ;;
    x86_64|amd64)  arch="x86_64" ;;
    *) fail "Prozessor „$(uname -m)“ wird nicht unterstützt (nur x86_64 und arm64)." ;;
  esac
  echo "$arch-$os"
}

sha256() { if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi; }

download() { # url file
  curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$2" "$1" || fail "Download fehlgeschlagen: $1"
}

# --- espflash (flash + serial monitor) ------------------------------------------------------
ensure_espflash() {
  if [[ -x "$ESPFLASH" ]] && "$ESPFLASH" --version 2>/dev/null | grep -q "${ESPFLASH_VERSION#v}"; then return; fi
  need curl "Bitte installieren."; need unzip "Bitte installieren."
  say "espflash $ESPFLASH_VERSION nach .tools/ laden"
  local triple tmp
  triple="$(host_triple)"
  # The musl build is static and runs on any x86_64 Linux.
  [[ "$triple" == "x86_64-unknown-linux-gnu" ]] && triple="x86_64-unknown-linux-musl"
  mkdir -p "$BIN"; tmp="$(mktemp -d)"
  download "https://github.com/esp-rs/espflash/releases/download/$ESPFLASH_VERSION/espflash-$triple.zip" "$tmp/espflash.zip"
  unzip -q -o "$tmp/espflash.zip" -d "$tmp"
  install -m 755 "$tmp/espflash" "$ESPFLASH"
  rm -rf "$tmp"
}

# --- Serial port and board ------------------------------------------------------------------
choose_port() {
  [[ -n "$port" ]] && { [[ -e "$port" ]] || fail "Port $port gibt es nicht."; return; }
  local ports=() p
  for p in /dev/cu.usbserial* /dev/cu.usbmodem* /dev/cu.SLAB_USBtoUART* /dev/cu.wchusbserial* /dev/ttyUSB* /dev/ttyACM*; do
    [[ -e "$p" ]] && ports+=("$p")
  done
  [[ ${#ports[@]} -gt 0 ]] || fail "Kein Board gefunden. USB-Datenkabel (kein reines Ladekabel) prüfen; beim ESP32-S3 die Buchse „COM“/„UART“ nehmen."
  if [[ ${#ports[@]} -eq 1 ]]; then
    port="${ports[0]}"
  else
    echo "Mehrere serielle Ports gefunden (beim ESP32-S3 ist die Buchse „USB“ keiner davon, sobald die Firmware läuft):"
    PS3="Nummer eingeben: "
    select port in "${ports[@]}"; do [[ -n "${port:-}" ]] && break; done
  fi
  echo "Port: $port"
}

detect_chip() {
  chip="$("$ESPFLASH" board-info --non-interactive --port "$port" 2>/dev/null \
    | sed -n 's/^Chip type: *\([a-z0-9]*\).*/\1/p')"
  case "$chip" in
    esp32)   echo "Board: ESP32 (klassisch, nur Bluetooth)" ;;
    esp32s3) echo "Board: ESP32-S3 (Bluetooth + USB)" ;;
    "") fail "Kein Chip an $port erkannt. Beim ESP32-S3 das Kabel an die Buchse „COM“/„UART“ stecken; sonst BOOT gedrückt halten und erneut versuchen." ;;
    *)  fail "Chip „$chip“ wird nicht unterstützt (nur esp32 und esp32s3)." ;;
  esac
}

# Restarts the board via the serial port and waits for the password and the address in its log.
read_boot_log() {
  local log pid i clean
  log="$(mktemp)"
  "$ESPFLASH" monitor --non-interactive --port "$port" >"$log" 2>&1 &
  pid=$!
  password=""; address=""
  for i in $(seq 1 90); do # up to 45 s: Wi-Fi join may take 15 s plus the access point fallback
    clean="$(tr -d '\033' <"$log")"
    password="$(sed -n 's/.*DEVICE-PASSWORD: \([A-Za-z0-9]*\).*/\1/p' <<<"$clean" | tail -1)"
    address="$(sed -n 's/.*ready: \(http:\/\/[0-9.]*\).*/\1/p' <<<"$clean" | tail -1)"
    [[ -n "$password" && -n "$address" ]] && break
    sleep 0.5
  done
  kill "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
  rm -f "$log"
  [[ -n "$password" ]] || fail "Kein Passwort im Log gefunden. Läuft die BLE-Typer-Firmware? (./deploy.sh monitor)"
}

show_access() {
  say "Zugang"
  echo "Gerätepasswort: $password"
  if [[ "$address" == "http://192.168.71.1" || -z "$address" ]]; then
    echo "Das Board hat seinen eigenen Hotspot geöffnet (kein Heim-WLAN eingerichtet oder nicht erreichbar):"
    echo "  1. WLAN „BLE-Typer“ (bzw. der Gerätename) mit dem Gerätepasswort verbinden"
    echo "  2. http://192.168.71.1 öffnen, mit dem Gerätepasswort anmelden"
    echo "  3. Unter „Heim-WLAN“ das eigene WLAN eintragen – danach ist es dort unter http://typer.local erreichbar"
  else
    echo "WebUI: http://typer.local  (oder $address), Anmeldung mit dem Gerätepasswort"
  fi
}

# --- Commands -------------------------------------------------------------------------------
cmd_flash() {
  ensure_espflash
  say "Board suchen"
  choose_port
  detect_chip
  local file="dist/esp32-ble-typer-$chip.elf"
  if [[ $local_build -eq 1 ]]; then
    [[ -f "$file" ]] || fail "$file fehlt – zuerst ./deploy.sh build ausführen."
    say "Eigenen Build flashen: $file"
  else
    local base tmp
    if [[ -n "$version" ]]; then base="https://github.com/$REPO/releases/download/$version"
    else base="https://github.com/$REPO/releases/latest/download"; fi
    say "Firmware laden: ${version:-neuestes Release} von github.com/$REPO"
    tmp="$(mktemp -d)"
    download "$base/esp32-ble-typer-$chip.elf" "$tmp/esp32-ble-typer-$chip.elf"
    download "$base/SHA256SUMS" "$tmp/SHA256SUMS"
    (cd "$tmp" && grep " esp32-ble-typer-$chip.elf\$" SHA256SUMS | sha256 -c - >/dev/null) \
      || fail "Prüfsumme der Firmware stimmt nicht – Download abgebrochen."
    echo "Prüfsumme ok."
    file="$tmp/esp32-ble-typer-$chip.elf"
  fi
  if [[ $erase -eq 1 ]]; then
    say "Flash komplett löschen (Werkseinstellungen)"
    "$ESPFLASH" erase-flash --non-interactive --port "$port"
  fi
  say "Flashen"
  "$ESPFLASH" flash --non-interactive --port "$port" "$file"
  say "Auf den Start warten"
  read_boot_log
  show_access
}

cmd_password() {
  ensure_espflash
  choose_port
  echo "Board wird neu gestartet …"
  read_boot_log
  show_access
}

cmd_monitor() {
  ensure_espflash
  choose_port
  exec "$ESPFLASH" monitor --port "$port"
}

# Installs rustup, the Xtensa Rust toolchain and ldproxy into .tools/ (nothing outside the project).
ensure_build_tools() {
  need curl "Bitte installieren."; need git "Bitte installieren."; need python3 "Bitte installieren (mit venv)."
  need cc "C-Compiler fehlt (macOS: xcode-select --install; Debian/Ubuntu: sudo apt install build-essential)."
  export RUSTUP_HOME="$TOOLS/rustup" CARGO_HOME="$TOOLS/cargo"
  export PATH="$CARGO_HOME/bin:$BIN:$PATH"
  unset RUSTUP_TOOLCHAIN
  local triple; triple="$(host_triple)"
  mkdir -p "$BIN"
  if [[ ! -x "$CARGO_HOME/bin/rustup" ]]; then
    say "rustup nach .tools/ installieren"
    download "https://static.rust-lang.org/rustup/dist/$triple/rustup-init" "$BIN/rustup-init"
    chmod +x "$BIN/rustup-init"
    "$BIN/rustup-init" -y --no-modify-path --profile minimal --default-toolchain stable
  fi
  if [[ ! -x "$BIN/espup" ]]; then
    say "espup $ESPUP_VERSION nach .tools/ laden"
    download "https://github.com/esp-rs/espup/releases/download/$ESPUP_VERSION/espup-$triple" "$BIN/espup"
    chmod +x "$BIN/espup"
  fi
  if [[ ! -f "$TOOLS/export-esp.sh" ]]; then
    say "Rust für ESP32 ($ESP_TOOLCHAIN_VERSION) installieren"
    "$BIN/espup" install --std --targets esp32,esp32s3 --toolchain-version "$ESP_TOOLCHAIN_VERSION" \
      --export-file "$TOOLS/export-esp.sh"
  fi
  if [[ ! -x "$CARGO_HOME/bin/ldproxy" ]]; then
    say "ldproxy $LDPROXY_VERSION installieren"
    # Explicit host target: the crate sources unpack below the project (CARGO_HOME is in .tools/),
    # so the project's .cargo/config.toml would otherwise cross-compile ldproxy for the ESP32.
    cargo +stable install ldproxy --version "$LDPROXY_VERSION" --locked --target "$triple"
  fi
  # shellcheck disable=SC1091
  source "$TOOLS/export-esp.sh"
}

cmd_build() {
  local chips=()
  case "$chip_opt" in
    all) chips=("${CHIPS[@]}") ;;
    esp32|esp32s3) chips=("$chip_opt") ;;
    *) fail "--chip: esp32, esp32s3 oder all" ;;
  esac
  ensure_build_tools
  mkdir -p dist
  local c
  for c in "${chips[@]}"; do
    say "Bauen: $c (der erste Build lädt ESP-IDF nach .embuild/)"
    cargo build --release --target "xtensa-$c-espidf"
    cp "target/xtensa-$c-espidf/release/esp32-ble-typer" "dist/esp32-ble-typer-$c.elf"
  done
  (cd dist && sha256 esp32-ble-typer-*.elf > SHA256SUMS)
  say "Fertig"
  ls -l dist
  echo "Flashen mit: ./deploy.sh flash --local"
}

cmd_clean() {
  say "Lösche .tools/ dist/ target/ .embuild/"
  rm -rf "$TOOLS" dist target .embuild
  # The only thing espup puts outside the project: a symlink to its libclang.
  local link="$HOME/.espup/esp-clang"
  if [[ -L "$link" && "$(readlink "$link")" == "$TOOLS"/* ]]; then
    rm "$link"
    rmdir "$HOME/.espup" 2>/dev/null || true
  fi
  echo "ok"
}

case "$cmd" in
  flash)    cmd_flash ;;
  build)    cmd_build ;;
  password) cmd_password ;;
  monitor)  cmd_monitor ;;
  clean)    cmd_clean ;;
  help)     usage ;;
  *) fail "Unbekannter Befehl „$cmd“ (siehe ./deploy.sh help)" ;;
esac
