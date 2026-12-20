//! HTTP server: web UI, JSON API, embedded d14n assets and captive-portal probe answers.

use std::{
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use esp_idf_svc::{
    http::{
        server::{Configuration, EspHttpConnection, EspHttpServer, Request},
        Method,
    },
    io::Write,
};
use typer_layout::{classify, Class, Os, Special};

use crate::{
    ble_kbd::Keyboard,
    settings::{id_from_hex, id_to_hex, DeviceId, DeviceMeta, Settings},
    typer::{StartError, Typer, MAX_TEXT},
};

const INDEX: &[u8] = include_bytes!("../assets/index.html");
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

type Req<'a, 'b> = Request<&'a mut EspHttpConnection<'b>>;
type HandlerResult = Result<(), anyhow::Error>;

struct App {
    kb: Arc<Keyboard>,
    typer: Arc<Typer>,
    settings: Arc<Mutex<Settings>>,
}

impl App {
    /// OS and tempo of the active target (defaults when none).
    fn target_meta(&self) -> DeviceMeta {
        match self.kb.target() {
            Some(id) => self.settings.lock().unwrap().device(&id),
            None => DeviceMeta::default(),
        }
    }
}

fn reply(req: Req, status: u16, ctype: &str, body: &[u8]) -> HandlerResult {
    req.into_response(status, None, &[("Content-Type", ctype), ("Cache-Control", "no-store")])?
        .write_all(body)?;
    Ok(())
}

fn ok(req: Req) -> HandlerResult {
    reply(req, 200, "text/plain; charset=utf-8", b"ok")
}

fn fail(req: Req, status: u16, text: &str) -> HandlerResult {
    reply(req, status, "text/plain; charset=utf-8", text.as_bytes())
}

fn start_error(req: Req, e: StartError) -> HandlerResult {
    match e {
        StartError::Busy => fail(req, 409, "Es läuft bereits ein Auftrag."),
        StartError::NotConnected => fail(req, 412, "Das Zielgerät ist nicht verbunden."),
        StartError::TooLong => fail(req, 413, &format!("Text zu lang (max. {} KB).", MAX_TEXT / 1024)),
    }
}

/// Reads the request body as UTF-8, up to `max` bytes.
fn body(req: &mut Req, max: usize) -> Result<Option<String>, anyhow::Error> {
    let len: usize = req.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
    if len > max {
        return Ok(None);
    }
    let mut buf = vec![0u8; len];
    let mut read = 0;
    while read < len {
        let n = req.read(&mut buf[read..])?;
        if n == 0 {
            break;
        }
        read += n;
    }
    buf.truncate(read);
    Ok(Some(String::from_utf8(buf)?))
}

/// Value of a query parameter (percent-decoded, `+` as space).
fn param(uri: &str, key: &str) -> Option<String> {
    let query = uri.split_once('?')?.1;
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        (k == key).then(|| percent_decode(v))
    })
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(b) => {
                        out.push(b);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn status_json(app: &App) -> String {
    let p = app.typer.progress();
    let target = app.kb.target();
    let settings = app.settings.lock().unwrap();
    let devices: Vec<String> = app
        .kb
        .known()
        .iter()
        .map(|id| {
            let m = settings.device(id);
            format!(
                r#"{{"id":"{}","name":{},"os":{},"tempo":{}}}"#,
                id_to_hex(id),
                json_str(&m.name),
                m.os,
                m.tempo
            )
        })
        .collect();
    format!(
        r#"{{"name":{},"connected":{},"pairing":{},"target":{},"phase":"{}","done":{},"total":{},"skipped":{},"devices":[{}]}}"#,
        json_str(NAME),
        app.kb.ready(),
        app.kb.pairing_left().map(|d| d.as_secs() + 1).unwrap_or(0),
        target.map(|id| format!("\"{}\"", id_to_hex(&id))).unwrap_or_else(|| "null".into()),
        p.phase.as_str(),
        p.done,
        p.total,
        p.skipped,
        devices.join(",")
    )
}

/// Classifies a text for the active target: untypable characters (unique) and counts.
fn check_json(text: &str, os: Os) -> String {
    let (mut skip, mut translit, mut unicode) = (String::new(), 0, 0);
    for c in text.chars() {
        match classify(c, os) {
            Class::Skip if !skip.contains(c) && skip.chars().count() < 20 => skip.push(c),
            Class::Translit => translit += 1,
            Class::Unicode => unicode += 1,
            _ => {}
        }
    }
    format!(r#"{{"skip":{},"translit":{translit},"unicode":{unicode}}}"#, json_str(&skip))
}

fn device_param(req: &Req) -> Option<DeviceId> {
    param(req.uri(), "id").as_deref().and_then(id_from_hex)
}

pub fn start(kb: Arc<Keyboard>, typer: Arc<Typer>, settings: Arc<Mutex<Settings>>) -> anyhow::Result<EspHttpServer<'static>> {
    let mut server = EspHttpServer::new(&Configuration {
        stack_size: 12288,
        max_uri_handlers: 32,
        ..Default::default()
    })?;
    let app = Arc::new(App { kb, typer, settings });

    server.fn_handler("/", Method::Get, |req| reply(req, 200, "text/html; charset=utf-8", INDEX))?;
    server.fn_handler("/d14n.min.css", Method::Get, |req| {
        req.into_response(200, None, &[("Content-Type", "text/css"), ("Cache-Control", "max-age=86400")])?
            .write_all(CSS)
    })?;
    server.fn_handler("/logo.svg", Method::Get, |req| {
        req.into_response(200, None, &[("Content-Type", "image/svg+xml"), ("Cache-Control", "max-age=86400")])?
            .write_all(LOGO)
    })?;

    let a = app.clone();
    server.fn_handler("/status", Method::Get, move |req| {
        reply(req, 200, "application/json", status_json(&a).as_bytes())
    })?;

    let a = app.clone();
    server.fn_handler("/check", Method::Post, move |mut req| {
        let Some(text) = body(&mut req, MAX_TEXT)? else { return start_error(req, StartError::TooLong) };
        let os = Os::from_index(a.target_meta().os);
        reply(req, 200, "application/json", check_json(&text, os).as_bytes())
    })?;

    let a = app.clone();
    server.fn_handler("/type", Method::Post, move |mut req| {
        let enter = param(req.uri(), "enter").as_deref() == Some("1");
        let Some(text) = body(&mut req, MAX_TEXT)? else { return start_error(req, StartError::TooLong) };
        let meta = a.target_meta();
        match a.typer.start(text, enter, Os::from_index(meta.os), meta.tempo) {
            Ok(()) => ok(req),
            Err(e) => start_error(req, e),
        }
    })?;

    let a = app.clone();
    server.fn_handler("/cancel", Method::Post, move |req| {
        a.typer.cancel();
        ok(req)
    })?;

    let a = app.clone();
    server.fn_handler("/resume", Method::Post, move |req| match a.typer.resume() {
        Ok(()) => ok(req),
        Err(e) => start_error(req, e),
    })?;

    let a = app.clone();
    server.fn_handler("/key", Method::Post, move |req| {
        let Some(key) = param(req.uri(), "k").as_deref().and_then(Special::from_name) else {
            return fail(req, 400, "Unbekannte Taste.");
        };
        let meta = a.target_meta();
        match a.typer.key(key, Os::from_index(meta.os), meta.tempo) {
            Ok(()) => ok(req),
            Err(e) => start_error(req, e),
        }
    })?;

    let a = app.clone();
    server.fn_handler("/pair", Method::Post, move |req| {
        a.kb.open_pairing();
        ok(req)
    })?;

    let a = app.clone();
    server.fn_handler("/target", Method::Post, move |req| {
        let id = device_param(&req);
        if id.is_some_and(|id| !a.kb.known().contains(&id)) {
            return fail(req, 404, "Unbekanntes Gerät.");
        }
        a.typer.cancel(); // F5: switching the target aborts a running job
        a.kb.set_target(id);
        a.settings.lock().unwrap().set_target(id.as_ref())?;
        ok(req)
    })?;

    let a = app.clone();
    server.fn_handler("/device", Method::Post, move |req| {
        let Some(id) = device_param(&req).filter(|id| a.kb.known().contains(id)) else {
            return fail(req, 404, "Unbekanntes Gerät.");
        };
        let uri = req.uri().to_string();
        let settings = a.settings.lock().unwrap();
        let mut meta = settings.device(&id);
        if let Some(name) = param(&uri, "name").map(|n| n.trim().replace(',', " ")).filter(|n| !n.is_empty()) {
            meta.name = name;
        }
        if let Some(os) = param(&uri, "os").and_then(|v| v.parse::<u8>().ok()) {
            meta.os = Os::from_index(os) as u8;
        }
        if let Some(tempo) = param(&uri, "tempo").and_then(|v| v.parse::<u8>().ok()) {
            meta.tempo = tempo.min(2);
        }
        settings.set_device(&id, &meta)?;
        drop(settings);
        ok(req)
    })?;

    let a = app.clone();
    server.fn_handler("/device/delete", Method::Post, move |req| {
        let Some(id) = device_param(&req) else { return fail(req, 404, "Unbekanntes Gerät.") };
        if a.kb.target() == Some(id) {
            a.typer.cancel();
            a.settings.lock().unwrap().set_target(None)?;
        }
        a.kb.remove(&id);
        a.settings.lock().unwrap().remove_device(&id)?;
        ok(req)
    })?;

    let a = app.clone();
    server.fn_handler("/devices/delete", Method::Post, move |req| {
        a.typer.cancel();
        let known = a.kb.known();
        a.kb.remove_all();
        let settings = a.settings.lock().unwrap();
        settings.set_target(None)?;
        for id in &known {
            settings.remove_device(id)?;
        }
        drop(settings);
        ok(req)
    })?;

    let a = app.clone();
    server.fn_handler("/wifi", Method::Post, move |mut req| {
        let pass = body(&mut req, 128)?.unwrap_or_default();
        if !(8..=63).contains(&pass.len()) || !pass.chars().all(|c| c.is_ascii_graphic() || c == ' ') {
            return fail(req, 400, "Passwort: 8–63 ASCII-Zeichen.");
        }
        a.settings.lock().unwrap().set_wifi_pass(&pass)?;
        log::warn!("Wi-Fi password changed, restarting");
        thread::spawn(|| {
            thread::sleep(Duration::from_secs(1));
            unsafe { esp_idf_svc::sys::esp_restart() };
        });
        reply(req, 200, "text/plain; charset=utf-8", "Gespeichert – Neustart …".as_bytes())
    })?;

    for &(path, status, ctype, body) in PROBES {
        server.fn_handler(path, Method::Get, move |req| {
            req.into_response(status, None, &[("Content-Type", ctype)])?.write_all(body.as_bytes())
        })?;
    }
    Ok(server)
}
