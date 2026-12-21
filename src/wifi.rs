//! Home Wi-Fi (station) with WPA2 access point fallback, catch-all DNS (AP only) and mDNS
//! (`typer.local`).

use std::{
    net::{Ipv4Addr, UdpSocket},
    thread,
    time::Duration,
};

use esp_idf_svc::{
    eventloop::{EspSubscription, EspSystemEventLoop, System},
    hal::modem::Modem,
    mdns::EspMdns,
    nvs::EspDefaultNvsPartition,
    sys::{esp_restart, esp_wifi_ap_get_sta_list, esp_wifi_connect, wifi_sta_list_t},
    wifi::{AccessPointConfiguration, AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi, WifiEvent},
};

/// Address of the access point (esp-idf-svc default for the AP netif).
pub const AP_IP: Ipv4Addr = Ipv4Addr::new(192, 168, 71, 1);
pub const SSID: &str = env!("TYPER_NAME");
pub const HOSTNAME: &str = "typer";

/// How the device is reachable on the network.
#[derive(Clone, Debug)]
pub enum Net {
    /// Joined the home Wi-Fi.
    Sta { ssid: String, ip: Ipv4Addr },
    /// Own access point; `home` is the configured home Wi-Fi that could not be joined, if any.
    Ap { home: Option<String> },
}

/// In fallback AP mode, restart after this long without any AP client to retry the home Wi-Fi
/// (e.g. the router came up after a power cut later than the ESP32).
const FALLBACK_RETRY: Duration = Duration::from_secs(5 * 60);

/// Keeps the Wi-Fi driver and the reconnect subscription alive.
pub struct Network {
    _wifi: BlockingWifi<EspWifi<'static>>,
    _reconnect: Option<EspSubscription<'static, System>>,
    pub net: Net,
}

/// Joins the home Wi-Fi if configured, otherwise (or when that fails) opens the access point.
pub fn start(
    modem: Modem<'static>,
    sysloop: EspSystemEventLoop,
    nvs: EspDefaultNvsPartition,
    ap_password: &str,
    sta: Option<(String, String)>,
) -> anyhow::Result<Network> {
    let mut wifi = BlockingWifi::wrap(EspWifi::new(modem, sysloop.clone(), Some(nvs))?, sysloop.clone())?;

    if let Some((ssid, pass)) = &sta {
        match join(&mut wifi, ssid, pass) {
            Ok(ip) => {
                log::info!("joined Wi-Fi '{ssid}' as {ip}");
                // The driver does not reconnect by itself, e.g. after a router restart.
                let reconnect = sysloop.subscribe::<WifiEvent, _>(|event| {
                    if let WifiEvent::StaDisconnected(_) = event {
                        unsafe { esp_wifi_connect() };
                    }
                })?;
                return Ok(Network { _wifi: wifi, _reconnect: Some(reconnect), net: Net::Sta { ssid: ssid.clone(), ip } });
            }
            Err(e) => {
                log::warn!("cannot join Wi-Fi '{ssid}' ({e}), falling back to the access point");
                let _ = wifi.stop();
            }
        }
    }

    wifi.set_configuration(&Configuration::AccessPoint(AccessPointConfiguration {
        ssid: SSID.try_into().map_err(|_| anyhow::anyhow!("SSID too long"))?,
        password: ap_password.try_into().map_err(|_| anyhow::anyhow!("password too long"))?,
        auth_method: AuthMethod::WPA2Personal,
        channel: 6,
        max_connections: 4,
        ..Default::default()
    }))?;
    wifi.start()?;
    wifi.wait_netif_up()?;
    log::info!("access point '{SSID}' up at {AP_IP}");
    spawn_dns()?;
    if sta.is_some() {
        spawn_fallback_retry()?;
    }
    Ok(Network { _wifi: wifi, _reconnect: None, net: Net::Ap { home: sta.map(|(ssid, _)| ssid) } })
}

fn join(wifi: &mut BlockingWifi<EspWifi<'static>>, ssid: &str, pass: &str) -> anyhow::Result<Ipv4Addr> {
    wifi.set_configuration(&Configuration::Client(ClientConfiguration {
        ssid: ssid.try_into().map_err(|_| anyhow::anyhow!("SSID too long"))?,
        password: pass.try_into().map_err(|_| anyhow::anyhow!("password too long"))?,
        auth_method: if pass.is_empty() { AuthMethod::None } else { AuthMethod::WPA2Personal },
        ..Default::default()
    }))?;
    wifi.start()?;
    wifi.connect()?;
    wifi.wait_netif_up()?;
    Ok(wifi.wifi().sta_netif().get_ip_info()?.ip)
}

/// Restarts once the fallback AP has had no client for FALLBACK_RETRY.
fn spawn_fallback_retry() -> anyhow::Result<()> {
    thread::Builder::new().name("ap-retry".into()).stack_size(3072).spawn(|| {
        let mut idle = Duration::ZERO;
        loop {
            thread::sleep(Duration::from_secs(10));
            let mut list = wifi_sta_list_t::default();
            let clients = if unsafe { esp_wifi_ap_get_sta_list(&mut list) } == 0 { list.num } else { 1 };
            idle = if clients == 0 { idle + Duration::from_secs(10) } else { Duration::ZERO };
            if idle >= FALLBACK_RETRY {
                log::warn!("no access point client for {}s, restarting to retry the home Wi-Fi", idle.as_secs());
                unsafe { esp_restart() };
            }
        }
    })?;
    Ok(())
}

pub fn start_mdns() -> anyhow::Result<EspMdns> {
    let mut mdns = EspMdns::take()?;
    mdns.set_hostname(HOSTNAME)?;
    mdns.set_instance_name(SSID)?;
    log::info!("mDNS: http://{HOSTNAME}.local");
    Ok(mdns)
}

/// Answers every DNS A query with the AP address, so any host name reaches the web UI.
fn spawn_dns() -> anyhow::Result<()> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 53))?;
    thread::Builder::new().name("dns".into()).stack_size(4096).spawn(move || {
        let mut buf = [0u8; 512];
        loop {
            let Ok((len, peer)) = socket.recv_from(&mut buf) else { continue };
            if let Some(resp) = dns_answer(&buf[..len]) {
                let _ = socket.send_to(&resp, peer);
            }
        }
    })?;
    Ok(())
}

/// Builds a response to a single-question query: an A record for AP_IP (other types get no answer).
fn dns_answer(q: &[u8]) -> Option<Vec<u8>> {
    if q.len() < 12 || q[2] & 0x80 != 0 || u16::from_be_bytes([q[4], q[5]]) != 1 {
        return None; // not a query, or not exactly one question
    }
    // Walk the QNAME labels to find the end of the question section.
    let mut i = 12;
    while i < q.len() && q[i] != 0 {
        i += q[i] as usize + 1;
    }
    let qend = i + 5; // zero byte + QTYPE + QCLASS
    if qend > q.len() {
        return None;
    }
    let is_a = q[i + 1..i + 3] == [0, 1];

    let mut r = Vec::with_capacity(qend + 16);
    r.extend_from_slice(&q[..2]); // ID
    r.extend_from_slice(&[0x81, 0x80]); // response, recursion desired + available, no error
    r.extend_from_slice(&[0, 1, 0, is_a as u8, 0, 0, 0, 0]); // QD=1, AN=0|1, NS=0, AR=0
    r.extend_from_slice(&q[12..qend]);
    if is_a {
        r.extend_from_slice(&[0xC0, 0x0C, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4]); // name ptr, A, IN, TTL 60
        r.extend_from_slice(&AP_IP.octets());
    }
    Some(r)
}
