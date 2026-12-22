#!/usr/bin/env bash
# Build and flash the BLE-Typer firmware, interactively.
#
#   ./flash.sh            asks for port, Wi-Fi password and options; the board type (ESP32 or
#                         ESP32-S3) is detected on the chosen port
#   ./flash.sh --monitor  additionally opens the serial monitor after flashing (Ctrl+C to quit)
#
# Steps: check tools -> serial port + board -> device password -> home Wi-Fi -> options -> build + flash.
set -euo pipefail
cd "$(dirname "$0")"

monitor=0
[[ "${1:-}" == "--monitor" ]] && monitor=1

say()  { printf '\n\033[1m%s\033[0m\n' "$*"; }
fail() { printf '\n\033[31mFehler:\033[0m %s\n' "$*" >&2; exit 1; }

# --- 1. Tools ---------------------------------------------------------------
say "1/6  Werkzeuge prüfen"
[[ -f "$HOME/export-esp.sh" ]] || fail "ESP-Toolchain fehlt. Einmalig installieren:
    cargo install espup ldproxy && cargo install espflash --version 4.5.0 --locked && espup install --targets esp32"
command -v espflash >/dev/null || fail "espflash fehlt:  cargo install espflash --version 4.5.0 --locked"
command -v ldproxy  >/dev/null || fail "ldproxy fehlt:  cargo install ldproxy"
# shellcheck disable=SC1091
source "$HOME/export-esp.sh"
echo "ok"

# --- 2. Serial port ---------------------------------------------------------
say "2/6  Seriellen Port wählen und Board erkennen"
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

# Board type from the chip itself; the S3 must be connected via its COM/UART socket.
chip="$(espflash board-info --non-interactive --port "$port" 2>/dev/null | sed -n 's/^Chip type: *\([a-z0-9]*\).*/\1/p')"
case "$chip" in
  esp32)   target="xtensa-esp32-espidf";   echo "Board: ESP32 (klassisch, nur Bluetooth)" ;;
  esp32s3) target="xtensa-esp32s3-espidf"; echo "Board: ESP32-S3" ;;
  "")      fail "Kein Chip an $port erkannt. Beim ESP32-S3 das Kabel an die Buchse „COM“/„UART“ stecken." ;;
  *)       fail "Chip „$chip“ wird nicht unterstützt (nur esp32 und esp32s3)." ;;
esac

# --- 3. Wi-Fi password ------------------------------------------------------
say "3/6  Gerätepasswort (eigener Hotspot + Anmeldung in der WebUI, wird eingebacken)"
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

# --- 4. Home Wi-Fi ----------------------------------------------------------
say "4/6  Heim-WLAN (optional; sonst nur eigener Hotspot)"
home_ssid=""; home_pass=""
if [[ -f home_wifi.txt ]]; then
  home_ssid="$(sed -n 1p home_wifi.txt)"; home_pass="$(sed -n 2p home_wifi.txt)"
fi
options=()
[[ -n "$home_ssid" ]] && options+=("Bisheriges behalten ($home_ssid)")
options+=("Heim-WLAN eingeben" "Kein Heim-WLAN (nur eigener Hotspot)")
PS3="Nummer eingeben: "
select choice in "${options[@]}"; do [[ -n "${choice:-}" ]] && break; done
case "$choice" in
  Bisheriges*) ;;
  Kein*) home_ssid=""; home_pass="" ;;
  *)
    while true; do
      read -r -p "WLAN-Name (SSID): " home_ssid
      [[ -n "$home_ssid" && ${#home_ssid} -le 32 ]] && break
      echo "Bitte 1–32 Zeichen."
    done
    while true; do
      read -r -s -p "WLAN-Passwort (leer bei offenem WLAN): " home_pass; echo
      [[ -z "$home_pass" || ( ${#home_pass} -ge 8 && ${#home_pass} -le 63 ) ]] && break
      echo "Bitte 8–63 Zeichen oder leer."
    done ;;
esac
printf '%s\n%s\n' "$home_ssid" "$home_pass" > home_wifi.txt
chmod 600 home_wifi.txt
[[ -n "$home_ssid" ]] && echo "Heim-WLAN: $home_ssid   (gespeichert in home_wifi.txt)" || echo "Kein Heim-WLAN."

# --- 4. Options -------------------------------------------------------------
say "5/6  Optionen"
read -r -p "Gerätename (WLAN/Bluetooth) [BLE-Typer]: " name
export TYPER_NAME="${name:-BLE-Typer}"
echo
echo "Hinweis: In der WebUI geändertes Passwort/Heim-WLAN und alle Bluetooth-Kopplungen bleiben"
echo "beim Flashen erhalten. Die neuen eingebackenen Werte gelten erst, wenn du"
echo "  - jetzt alles löschst (Werkseinstellungen) oder"
echo "  - nach dem Flashen beim Einschalten die BOOT-Taste 5 s hältst."
read -r -p "Werkseinstellungen herstellen (Passwort, Kopplungen, Geräte löschen)? [j/N]: " erase

# --- 5. Build + flash -------------------------------------------------------
say "6/6  Bauen und flashen"
unset WIFI_PASS HOME_SSID HOME_PASS # build.rs reads wifi_pass.txt and home_wifi.txt
cargo build --release --target "$target"
if [[ "$erase" =~ ^[jJyY]$ ]]; then
  echo "Lösche den kompletten Flash …"
  espflash erase-flash --port "$port"
fi
espflash flash --port "$port" "target/$target/release/esp32-ble-typer"

say "Fertig."
if [[ -n "$home_ssid" ]]; then
  echo "WebUI:    http://typer.local  (im Heim-WLAN „$home_ssid“)"
  echo "          Ist es nicht erreichbar, öffnet das Gerät seinen Hotspot „$TYPER_NAME“ → http://192.168.71.1"
else
  echo "WLAN:     $TYPER_NAME"
  echo "WebUI:    http://typer.local  (oder http://192.168.71.1)"
fi
echo "Passwort: $pass   (Hotspot + Anmeldung)"
if [[ $monitor -eq 1 ]]; then
  say "Serieller Monitor (Beenden mit Ctrl+C)"
  exec espflash monitor --port "$port"
fi
