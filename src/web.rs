//! HTTP server: web UI, embedded d14n assets and captive-portal probe answers.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use esp_idf_svc::{
    http::{server::{Configuration, EspHttpServer}, Method},
    io::Write,
};

use crate::{ble_kbd::Keyboard, settings::{id_to_hex, Settings}};

const CSS: &[u8] = include_bytes!("../assets/d14n.min.css");
const LOGO: &[u8] = include_bytes!("../assets/d14n-logo.svg");
const NAME: &str = env!("TYPER_NAME");

/// Paths the OSes probe to detect a captive portal, with the "internet ok" answer each expects.
const PROBES: &[(&str, u16, &str, &str)] = &[
    ("/generate_204", 204, "text/plain", ""),                       // Android/Chrome
    ("/gen_204", 204, "text/plain", ""),                            // Android
    ("/hotspot-detect.html", 200, "text/html",                      // Apple
     "<HTML><HEAD><TITLE>Success</TITLE></HEAD><BODY>Success</BODY></HTML>"),
    ("/library/test/success.html", 200, "text/html",                // Apple (older)
     "<HTML><HEAD><TITLE>Success</TITLE></HEAD><BODY>Success</BODY></HTML>"),
    ("/connecttest.txt", 200, "text/plain", "Microsoft Connect Test"), // Windows
    ("/ncsi.txt", 200, "text/plain", "Microsoft NCSI"),             // Windows (older)
];

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Temporary page for step 3 (BLE test); replaced by the full UI later.
fn index(kb: &Keyboard, settings: &Settings) -> String {
    let status = if kb.ready() { "verbunden" } else { "nicht verbunden" };
    let pairing = match kb.pairing_left() {
        Some(d) => format!("Kopplung offen ({}s)", d.as_secs()),
        None => "Kopplung geschlossen".into(),
    };
    let target = kb.target();
    let devices: String = kb
        .known()
        .iter()
        .map(|id| {
            let mark = if Some(*id) == target { " (Ziel)" } else { "" };
            format!("<li>{} <code>{}</code>{mark}</li>", esc(&settings.device(id).name), id_to_hex(id))
        })
        .collect();
    format!(
        r#"<!doctype html><html lang="de"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{NAME}</title><link rel="stylesheet" href="/d14n.min.css"></head>
<body><main class="d14n-container d14n-stack">
<div class="d14n-brand"><img class="d14n-brand__logo" src="/logo.svg" alt="d14n">
<span class="d14n-brand__title">{NAME}</span></div>
<div class="d14n-card d14n-stack"><p>Bluetooth: <strong>{status}</strong> · {pairing}</p>
<ul>{devices}</ul>
<form method="post" action="/pair"><button class="d14n-btn">Kopplung erlauben</button></form>
<form method="post" action="/test"><button class="d14n-btn d14n-btn--primary">Test tippen</button></form>
</div></main></body></html>"#
    )
}

/// Minimal US/DE-safe test text: lowercase letters without y/z, digits and space.
fn type_test(kb: &Keyboard) {
    for c in "hallo test 123\n".chars() {
        let key = match c {
            'a'..='x' => 0x04 + (c as u8 - b'a'),
            '1'..='9' => 0x1e + (c as u8 - b'1'),
            ' ' => 0x2c,
            '\n' => 0x28,
            _ => continue,
        };
        kb.tap(0, key, Duration::from_millis(10));
    }
}

fn see_other(req: esp_idf_svc::http::server::Request<&mut esp_idf_svc::http::server::EspHttpConnection>)
    -> Result<(), esp_idf_svc::io::EspIOError> {
    req.into_response(303, None, &[("Location", "/")])?;
    Ok(())
}

pub fn start(kb: Arc<Keyboard>, settings: Arc<Mutex<Settings>>) -> anyhow::Result<EspHttpServer<'static>> {
    let mut server = EspHttpServer::new(&Configuration {
        stack_size: 10240,
        max_uri_handlers: 32,
        ..Default::default()
    })?;

    let (k, s) = (kb.clone(), settings.clone());
    server.fn_handler("/", Method::Get, move |req| {
        let html = index(&k, &s.lock().unwrap());
        req.into_response(200, None, &[("Content-Type", "text/html; charset=utf-8")])?
            .write_all(html.as_bytes())
    })?;
    let k = kb.clone();
    server.fn_handler("/pair", Method::Post, move |req| {
        k.open_pairing();
        see_other(req)
    })?;
    let k = kb.clone();
    server.fn_handler("/test", Method::Post, move |req| {
        if k.ready() {
            type_test(&k);
        }
        see_other(req)
    })?;
    server.fn_handler("/d14n.min.css", Method::Get, |req| {
        req.into_response(200, None, &[("Content-Type", "text/css"), ("Cache-Control", "max-age=86400")])?
            .write_all(CSS)
    })?;
    server.fn_handler("/logo.svg", Method::Get, |req| {
        req.into_response(200, None, &[("Content-Type", "image/svg+xml"), ("Cache-Control", "max-age=86400")])?
            .write_all(LOGO)
    })?;
    for &(path, status, ctype, body) in PROBES {
        server.fn_handler(path, Method::Get, move |req| {
            req.into_response(status, None, &[("Content-Type", ctype)])?.write_all(body.as_bytes())
        })?;
    }
    Ok(server)
}
