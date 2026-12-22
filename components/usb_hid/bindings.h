// Rust bindings for TinyUSB (ESP32-S3 only; empty on chips without the esp_tinyusb component).
#if __has_include("tinyusb.h")
// Normally a compile option of the esp_tinyusb component, which bindgen does not see.
#define CFG_TUSB_MCU OPT_MCU_ESP32S3
#include "tinyusb.h"
#include "class/hid/hid_device.h"
#endif
