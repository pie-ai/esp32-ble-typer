#!/usr/bin/env bash
# Build and flash the BLE-Typer firmware, interactively.
#
#   ./flash.sh            asks for port, Wi-Fi password and options
#   ./flash.sh --monitor  additionally opens the serial monitor after flashing (Ctrl+C to quit)
#
# Steps: check tools -> choose serial port -> choose Wi-Fi password -> build -> flash.
set -euo pipefail
cd "$(dirname "$0")"

monitor=0
[[ "${1:-}" == "--monitor" ]] && monitor=1

say()  { printf '\n\033[1m%s\033[0m\n' "$*"; }
fail() { printf '\n\033[31mFehler:\033[0m %s\n' "$*" >&2; exit 1; }

# --- 1. Tools ---------------------------------------------------------------
say "1/5  Werkzeuge prüfen"
[[ -f "$HOME/export-esp.sh" ]] || fail "ESP-Toolchain fehlt. Einmalig installieren:
    cargo install espup ldproxy && cargo install espflash --version 4.5.0 --locked && espup install --targets esp32"
command -v espflash >/dev/null || fail "espflash fehlt:  cargo install espflash --version 4.5.0 --locked"
command -v ldproxy  >/dev/null || fail "ldproxy fehlt:  cargo install ldproxy"
# shellcheck disable=SC1091
source "$HOME/export-esp.sh"
echo "ok"

# --- 2. Serial port ---------------------------------------------------------
say "2/5  Seriellen Port wählen"
ports=()
for p in /dev/cu.usbserial* /dev/cu.usbmodem* /dev/cu.SLAB_USBtoUART* /dev/cu.wchusbserial* /dev/ttyUSB* /dev/ttyACM*; do
  [[ -e "$p" ]] && ports+=("$p")
done
[[ ${#ports[@]} -gt 0 ]] || fail "Kein ESP32 gefunden. USB-Datenkabel (kein reines Ladekabel) prüfen und erneut versuchen."
if [[ ${#ports[@]} -eq 1 ]]; then
  port="${ports[0]}"
  echo "Gefunden: $port"
else
  echo "(Zwei Einträge für dasselbe Board, z. B. usbserial-… und SLAB_USBtoUART, sind normal – beide gehen.)"
  PS3="Nummer eingeben: "
  select port in "${ports[@]}"; do [[ -n "${port:-}" ]] && break; done
fi

# --- 3. Wi-Fi password ------------------------------------------------------
say "3/5  WLAN-Passwort (wird in die Firmware eingebacken)"
current=""
[[ -f wifi_pass.txt ]] && current="$(tr -d '[:space:]' < wifi_pass.txt)"
options=()
[[ -n "$current" ]] && options+=("Bisheriges behalten ($current)")
options+=("Zufälliges neues erzeugen" "Selbst eingeben")
PS3="Nummer eingeben: "
select choice in "${options[@]}"; do [[ -n "${choice:-}" ]] && break; done
case "$choice" in
  Bisheriges*) pass="$current" ;;
  Zufälliges*)
    pass="$(LC_ALL=C tr -dc 'abcdefghjkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789' < /dev/urandom | head -c 20)" ;;
  *)
    while true; do
      read -r -p "Passwort (8–63 Zeichen, ASCII): " pass
      [[ ${#pass} -ge 8 && ${#pass} -le 63 && "$pass" =~ ^[[:print:]]+$ ]] && break
      echo "Bitte 8–63 druckbare ASCII-Zeichen."
    done ;;
esac
printf '%s\n' "$pass" > wifi_pass.txt
chmod 600 wifi_pass.txt
echo "Passwort: $pass   (gespeichert in wifi_pass.txt)"

# --- 4. Options -------------------------------------------------------------
say "4/5  Optionen"
read -r -p "Gerätename (WLAN/Bluetooth) [BLE-Typer]: " name
export TYPER_NAME="${name:-BLE-Typer}"
echo
echo "Hinweis: Ein in der WebUI geändertes WLAN-Passwort und alle Bluetooth-Kopplungen bleiben"
echo "beim Flashen erhalten. Das neue eingebackene Passwort gilt erst, wenn du"
echo "  - jetzt alles löschst (Werkseinstellungen) oder"
echo "  - nach dem Flashen beim Einschalten die BOOT-Taste 5 s hältst."
read -r -p "Werkseinstellungen herstellen (Passwort, Kopplungen, Geräte löschen)? [j/N]: " erase

# --- 5. Build + flash -------------------------------------------------------
say "5/5  Bauen und flashen"
unset WIFI_PASS # build.rs reads wifi_pass.txt
cargo build --release
if [[ "$erase" =~ ^[jJyY]$ ]]; then
  echo "Lösche den kompletten Flash …"
  espflash erase-flash --port "$port"
fi
espflash flash --port "$port" target/xtensa-esp32-espidf/release/esp32-ble-typer

say "Fertig."
echo "WLAN:     $TYPER_NAME"
echo "Passwort: $pass"
echo "WebUI:    http://typer.local  (oder http://192.168.71.1)"
if [[ $monitor -eq 1 ]]; then
  say "Serieller Monitor (Beenden mit Ctrl+C)"
  exec espflash monitor --port "$port"
fi
