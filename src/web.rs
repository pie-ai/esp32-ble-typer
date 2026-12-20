//! HTTP server: web UI, embedded d14n assets and captive-portal probe answers.

use esp_idf_svc::{
    http::{server::{Configuration, EspHttpServer}, Method},
    io::Write,
};

const CSS: &[u8] = include_bytes!("../assets/d14n.min.css");
const LOGO: &[u8] = include_bytes!("../assets/d14n-logo.svg");

const INDEX: &str = concat!(
    r#"<!doctype html><html lang="de"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>"#, env!("TYPER_NAME"), r#"</title><link rel="stylesheet" href="/d14n.min.css"></head>
<body><main class="d14n-container d14n-stack">
<div class="d14n-brand"><img class="d14n-brand__logo" src="/logo.svg" alt="d14n">
<span class="d14n-brand__title">"#, env!("TYPER_NAME"), r#"</span></div>
<div class="d14n-card"><p>Access point is running. The keyboard UI follows.</p></div>
</main></body></html>"#
);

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

pub fn start() -> anyhow::Result<EspHttpServer<'static>> {
    let mut server = EspHttpServer::new(&Configuration {
        stack_size: 10240,
        max_uri_handlers: 32,
        ..Default::default()
    })?;

    server.fn_handler("/", Method::Get, |req| {
        req.into_response(200, None, &[("Content-Type", "text/html; charset=utf-8")])?
            .write_all(INDEX.as_bytes())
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
