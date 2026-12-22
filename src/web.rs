//! HTTP server: web UI, JSON API, embedded d14n assets and captive-portal probe answers.
//!
//! Access: everything except the page shell, its assets and the captive-portal probes requires a
//! session cookie, obtained by logging in with the device password. Sessions live in RAM only.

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
    output::{Output, HAS_USB},
    settings::{id_from_hex, DeviceId, DeviceMeta, Settings, Target},
    typer::{StartError, Typer, MAX_TEXT},
    wifi::Net,
};

const INDEX: &[u8] = include_bytes!("../assets/index.html");
const CSS: &[u8] = include_bytes!("../assets/d14n.min.css");
const LOGO: &[u8] = include_bytes!("../assets/d14n-logo.svg");
const NAME: &str = env!("TYPER_NAME");
/// Open sessions kept at most; the oldest is dropped beyond that.
const MAX_SESSIONS: usize = 8;
/// Session cookie lifetime (sessions also end with every restart).
const SESSION_MAX_AGE: u32 = 30 * 24 * 3600;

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
    out: Arc<Output>,
    typer: Arc<Typer>,
    settings: Arc<Mutex<Settings>>,
    net: Net,
    password: String,
    sessions: Mutex<Vec<String>>,
}

impl App {
    fn authed(&self, req: &Req) -> bool {
        session_id(req).is_some_and(|sid| self.sessions.lock().unwrap().iter().any(|s| *s == sid))
    }

    fn new_session(&self) -> String {
        let sid: String = (0..4).map(|_| format!("{:08x}", unsafe { esp_idf_svc::sys::esp_random() })).collect();
        let mut sessions = self.sessions.lock().unwrap();
        if sessions.len() >= MAX_SESSIONS {
            sessions.remove(0);
        }
        sessions.push(sid.clone());
        sid
    }

    /// OS and tempo of the active target (defaults when none).
    fn target_meta(&self) -> DeviceMeta {
        match self.out.target() {
            Some(t) => self.settings.lock().unwrap().device(t),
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

fn denied(req: Req) -> HandlerResult {
    fail(req, 401, "Bitte anmelden.")
}

/// Value of the `sid` cookie.
fn session_id(req: &Req) -> Option<String> {
    req.header("Cookie")?
        .split(';')
        .find_map(|c| c.trim().strip_prefix("sid=").map(str::to_string))
}

fn restart_soon() {
    thread::spawn(|| {
        thread::sleep(Duration::from_secs(1));
        unsafe { esp_idf_svc::sys::esp_restart() };
    });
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
    let target = app.out.target();
    let settings = app.settings.lock().unwrap();
    // The USB target comes first and is fixed (cannot be paired or deleted).
    let usb = HAS_USB.then_some(Target::Usb);
    let devices: Vec<String> = usb
        .into_iter()
        .chain(app.kb.known().into_iter().map(Target::Ble))
        .map(|t| {
            let m = settings.device(t);
            format!(
                r#"{{"id":"{}","usb":{},"name":{},"os":{},"tempo":{}}}"#,
                t.to_id(),
                t == Target::Usb,
                json_str(&m.name),
                m.os,
                m.tempo
            )
        })
        .collect();
    let home = settings.sta().map(|(ssid, _)| ssid).unwrap_or_default();
    let net = match &app.net {
        Net::Sta { ssid, ip } => format!(r#"{{"mode":"sta","ssid":{},"ip":"{ip}"}}"#, json_str(ssid)),
        Net::Ap { home } => format!(r#"{{"mode":"ap","ssid":{}}}"#, json_str(home.as_deref().unwrap_or(""))),
    };
    format!(
        r#"{{"name":{},"net":{net},"home":{},"connected":{},"pairing":{},"target":{},"phase":"{}","done":{},"total":{},"skipped":{},"devices":[{}]}}"#,
        json_str(NAME),
        json_str(&home),
        app.out.ready(),
        app.kb.pairing_left().map(|d| d.as_secs() + 1).unwrap_or(0),
        target.map(|t| format!("\"{}\"", t.to_id())).unwrap_or_else(|| "null".into()),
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

/// Target from the `id` parameter, if it exists (USB only on boards that have it).
fn target_param(app: &App, req: &Req) -> Option<Target> {
    param(req.uri(), "id").as_deref().and_then(Target::from_id).filter(|t| match t {
        Target::Usb => HAS_USB,
        Target::Ble(id) => app.kb.known().contains(id),
    })
}

pub fn start(
    kb: Arc<Keyboard>,
    out: Arc<Output>,
    typer: Arc<Typer>,
    settings: Arc<Mutex<Settings>>,
    net: Net,
    password: String,
) -> anyhow::Result<EspHttpServer<'static>> {
    let mut server = EspHttpServer::new(&Configuration {
        stack_size: 12288,
        max_uri_handlers: 32,
        ..Default::default()
    })?;
    let app = Arc::new(App { kb, out, typer, settings, net, password, sessions: Mutex::new(Vec::new()) });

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
        if !a.authed(&req) {
            return denied(req);
        }
        reply(req, 200, "application/json", status_json(&a).as_bytes())
    })?;

    let a = app.clone();
    server.fn_handler("/check", Method::Post, move |mut req| {
        if !a.authed(&req) {
            return denied(req);
        }
        let Some(text) = body(&mut req, MAX_TEXT)? else { return start_error(req, StartError::TooLong) };
        let os = Os::from_index(a.target_meta().os);
        reply(req, 200, "application/json", check_json(&text, os).as_bytes())
    })?;

    let a = app.clone();
    server.fn_handler("/type", Method::Post, move |mut req| {
        if !a.authed(&req) {
            return denied(req);
        }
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
        if !a.authed(&req) {
            return denied(req);
        }
        a.typer.cancel();
        ok(req)
    })?;

    let a = app.clone();
    server.fn_handler("/resume", Method::Post, move |req| {
        if !a.authed(&req) {
            return denied(req);
        }
        match a.typer.resume() {
            Ok(()) => ok(req),
            Err(e) => start_error(req, e),
        }
    })?;

    let a = app.clone();
    server.fn_handler("/key", Method::Post, move |req| {
        if !a.authed(&req) {
            return denied(req);
        }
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
        if !a.authed(&req) {
            return denied(req);
        }
        a.kb.open_pairing();
        ok(req)
    })?;

    let a = app.clone();
    server.fn_handler("/target", Method::Post, move |req| {
        if !a.authed(&req) {
            return denied(req);
        }
        let target = target_param(&a, &req);
        if target.is_none() && param(req.uri(), "id").is_some_and(|id| !id.is_empty()) {
            return fail(req, 404, "Unbekanntes Gerät.");
        }
        a.typer.cancel(); // F5: switching the target aborts a running job
        a.out.set_target(target);
        a.settings.lock().unwrap().set_target(target)?;
        ok(req)
    })?;

    let a = app.clone();
    server.fn_handler("/device", Method::Post, move |req| {
        if !a.authed(&req) {
            return denied(req);
        }
        let Some(target) = target_param(&a, &req) else {
            return fail(req, 404, "Unbekanntes Gerät.");
        };
        let uri = req.uri().to_string();
        let settings = a.settings.lock().unwrap();
        let mut meta = settings.device(target);
        if let Some(name) = param(&uri, "name").map(|n| n.trim().replace(',', " ")).filter(|n| !n.is_empty()) {
            meta.name = name;
        }
        if let Some(os) = param(&uri, "os").and_then(|v| v.parse::<u8>().ok()) {
            meta.os = Os::from_index(os) as u8;
        }
        if let Some(tempo) = param(&uri, "tempo").and_then(|v| v.parse::<u8>().ok()) {
            meta.tempo = tempo.min(2);
        }
        settings.set_device(target, &meta)?;
        drop(settings);
        ok(req)
    })?;

    let a = app.clone();
    server.fn_handler("/device/delete", Method::Post, move |req| {
        if !a.authed(&req) {
            return denied(req);
        }
        let Some(id) = device_param(&req) else { return fail(req, 404, "Unbekanntes Gerät.") };
        if a.out.target() == Some(Target::Ble(id)) {
            a.typer.cancel();
            a.settings.lock().unwrap().set_target(None)?;
        }
        a.kb.remove(&id);
        a.settings.lock().unwrap().remove_device(&id)?;
        ok(req)
    })?;

    let a = app.clone();
    server.fn_handler("/devices/delete", Method::Post, move |req| {
        if !a.authed(&req) {
            return denied(req);
        }
        // A USB target stays selected; only BLE pairings are deleted.
        let ble_target = a.out.target() != Some(Target::Usb);
        if ble_target {
            a.typer.cancel();
        }
        let known = a.kb.known();
        a.kb.remove_all();
        let settings = a.settings.lock().unwrap();
        if ble_target {
            settings.set_target(None)?;
        }
        for id in &known {
            settings.remove_device(id)?;
        }
        drop(settings);
        ok(req)
    })?;

    let a = app.clone();
    server.fn_handler("/wifi", Method::Post, move |mut req| {
        if !a.authed(&req) {
            return denied(req);
        }
        let pass = body(&mut req, 128)?.unwrap_or_default();
        if !(8..=63).contains(&pass.len()) || !pass.chars().all(|c| c.is_ascii_graphic() || c == ' ') {
            return fail(req, 400, "Passwort: 8–63 ASCII-Zeichen.");
        }
        a.settings.lock().unwrap().set_wifi_pass(&pass)?;
        log::warn!("device password changed, restarting");
        restart_soon();
        reply(req, 200, "text/plain; charset=utf-8", "Gespeichert – Neustart …".as_bytes())
    })?;

    // Body: SSID, newline, password. Empty SSID = access point only.
    let a = app.clone();
    server.fn_handler("/sta", Method::Post, move |mut req| {
        if !a.authed(&req) {
            return denied(req);
        }
        let raw = body(&mut req, 256)?.unwrap_or_default();
        let (ssid, pass) = raw.split_once('\n').unwrap_or((&raw, ""));
        if ssid.len() > 32 || !(pass.is_empty() || (8..=63).contains(&pass.len())) {
            return fail(req, 400, "WLAN-Name max. 32 Zeichen, Passwort leer oder 8–63 Zeichen.");
        }
        a.settings.lock().unwrap().set_sta(ssid, pass)?;
        log::warn!("home Wi-Fi changed to '{ssid}', restarting");
        restart_soon();
        reply(req, 200, "text/plain; charset=utf-8", "Gespeichert – Neustart …".as_bytes())
    })?;

    let a = app.clone();
    server.fn_handler("/login", Method::Post, move |mut req| {
        let pass = body(&mut req, 128)?.unwrap_or_default();
        if pass != a.password {
            thread::sleep(Duration::from_secs(1)); // slows down guessing
            return fail(req, 403, "Falsches Passwort.");
        }
        let cookie = format!("sid={}; Path=/; Max-Age={SESSION_MAX_AGE}; HttpOnly; SameSite=Strict", a.new_session());
        req.into_response(200, None, &[("Content-Type", "text/plain"), ("Set-Cookie", &cookie)])?.write_all(b"ok")?;
        Ok(())
    })?;

    let a = app.clone();
    server.fn_handler("/logout", Method::Post, move |req| -> HandlerResult {
        if let Some(sid) = session_id(&req) {
            a.sessions.lock().unwrap().retain(|s| *s != sid);
        }
        req.into_response(200, None, &[("Content-Type", "text/plain"), ("Set-Cookie", "sid=; Path=/; Max-Age=0")])?
            .write_all(b"ok")?;
        Ok(())
    })?;

    for &(path, status, ctype, body) in PROBES {
        server.fn_handler(path, Method::Get, move |req| {
            req.into_response(status, None, &[("Content-Type", ctype)])?.write_all(body.as_bytes())
        })?;
    }
    Ok(server)
}
