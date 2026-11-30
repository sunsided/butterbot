//! Measures whether Bluetooth, the Wi-Fi access point and the user interface library fit
//! the app partition of the controller together. Never flashed.

use esp_idf_svc::bt::ble::gap::EspBleGap;
use esp_idf_svc::bt::ble::gatt::client::EspGattc;
use esp_idf_svc::bt::{Ble, BtDriver};
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use esp_idf_svc::sys::{self, lvgl};
use esp_idf_svc::wifi::{AccessPointConfiguration, AuthMethod, Configuration, EspWifi};
use std::net::UdpSocket;
use std::sync::Arc;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let peripherals = Peripherals::take()?;
    let events = EspSystemEventLoop::take()?;
    let nvs = EspDefaultNvsPartition::take()?;
    let (wifi_modem, bluetooth_modem) = peripherals.modem.split();

    let driver: Arc<BtDriver<'static, Ble>> =
        Arc::new(BtDriver::new(bluetooth_modem, Some(nvs.clone()))?);
    let _gap = EspBleGap::new(driver.clone())?;
    let _client = EspGattc::new(driver)?;

    let mut wifi = EspWifi::new(wifi_modem, events, Some(nvs))?;
    wifi.set_configuration(&Configuration::AccessPoint(AccessPointConfiguration {
        ssid: "spike".try_into().map_err(|_| "name")?,
        password: "spikespike".try_into().map_err(|_| "password")?,
        auth_method: AuthMethod::WPA2Personal,
        ..Default::default()
    }))?;
    wifi.start()?;
    let _feed = UdpSocket::bind("0.0.0.0:6000")?;

    // SAFETY: LVGL is used from this thread only, and `lv_init` comes first.
    unsafe {
        lvgl::lv_init();
        let display = lvgl::lv_display_create(128, 128);
        lvgl::lv_display_set_color_format(display, lvgl::lv_color_format_t_LV_COLOR_FORMAT_RGB565);
        let screen = lvgl::lv_obj_create(std::ptr::null_mut());
        let label = lvgl::lv_label_create(screen);
        lvgl::lv_label_set_text(label, c"spike".as_ptr());
        let image = lvgl::lv_image_create(screen);
        lvgl::lv_image_set_src(image, c"S:/t_1/butter.bin".as_ptr().cast());
        let _slider = lvgl::lv_slider_create(screen);
        let _bar = lvgl::lv_bar_create(screen);
        lvgl::lv_screen_load(screen);

        loop {
            let wait = lvgl::lv_timer_handler();
            std::thread::sleep(std::time::Duration::from_millis(u64::from(
                wait.clamp(1, 33),
            )));
        }
    }
}
