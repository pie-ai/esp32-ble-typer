//! WPA2 access point, catch-all DNS responder and mDNS (`typer.local`).

use std::{net::{Ipv4Addr, UdpSocket}, thread};

use esp_idf_svc::{
    eventloop::EspSystemEventLoop,
    hal::modem::Modem,
    mdns::EspMdns,
    nvs::EspDefaultNvsPartition,
    wifi::{AccessPointConfiguration, AuthMethod, BlockingWifi, Configuration, EspWifi},
};

/// Address of the access point (esp-idf-svc default for the AP netif).
pub const AP_IP: Ipv4Addr = Ipv4Addr::new(192, 168, 71, 1);
pub const SSID: &str = env!("TYPER_NAME");
pub const HOSTNAME: &str = "typer";

pub fn start_ap(
    modem: Modem<'static>,
    sysloop: EspSystemEventLoop,
    nvs: EspDefaultNvsPartition,
    password: &str,
) -> anyhow::Result<BlockingWifi<EspWifi<'static>>> {
    let mut wifi = BlockingWifi::wrap(EspWifi::new(modem, sysloop.clone(), Some(nvs))?, sysloop)?;
    wifi.set_configuration(&Configuration::AccessPoint(AccessPointConfiguration {
        ssid: SSID.try_into().map_err(|_| anyhow::anyhow!("SSID too long"))?,
        password: password.try_into().map_err(|_| anyhow::anyhow!("password too long"))?,
        auth_method: AuthMethod::WPA2Personal,
        channel: 6,
        max_connections: 4,
        ..Default::default()
    }))?;
    wifi.start()?;
    wifi.wait_netif_up()?;
    log::info!("access point '{SSID}' up at {AP_IP}");
    Ok(wifi)
}

pub fn start_mdns() -> anyhow::Result<EspMdns> {
    let mut mdns = EspMdns::take()?;
    mdns.set_hostname(HOSTNAME)?;
    mdns.set_instance_name(SSID)?;
    log::info!("mDNS: http://{HOSTNAME}.local");
    Ok(mdns)
}

/// Answers every DNS A query with the AP address, so any host name reaches the web UI.
pub fn spawn_dns() -> anyhow::Result<()> {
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
