//! Serves the app to a browser on this computer, for working on the interface
//! and for its tests. The packaged app does not contain it.
//!
//!     cargo run --features bridge --bin gr-desk-bridge -- <folder for its files> [port]
//!
//! The interface comes from `dist` when it has been built, or from `npm run
//! dev`, which passes requests on to here.

use gr_desk_core::app::{App, NoCameras};
use serde_json::{json, Value};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use tiny_http::{Header, Method, Request, Response, Server};

/// Everything that has happened. The browser asks for what is new again and
/// again, saying how much it has had, and each request waits until there is
/// more. A page that was closed while waiting takes nothing from the next one.
#[derive(Default)]
struct Mail {
    events: Mutex<Vec<Value>>,
    arrived: Condvar,
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = args.next().expect("the folder to keep the app's files in");
    let port = args.next().unwrap_or_else(|| "4519".into());
    let mail = Arc::new(Mail::default());
    let post = mail.clone();
    let app = App::new(
        dir.into(),
        Box::new(NoCameras),
        Box::new(move |event| {
            post.events.lock().unwrap().push(event);
            post.arrived.notify_all();
        }),
    )
    .expect("the folder can be used");
    app.watch();
    let server = Arc::new(Server::http(format!("127.0.0.1:{port}")).expect("the port is free"));
    println!("http://127.0.0.1:{port}");
    let hands: Vec<_> = (0..16)
        .map(|_| {
            let (server, app, mail) = (server.clone(), app.clone(), mail.clone());
            std::thread::spawn(move || {
                while let Ok(request) = server.recv() {
                    answer(request, &app, &mail);
                }
            })
        })
        .collect();
    hands.into_iter().for_each(|h| h.join().unwrap());
}

fn answer(mut request: Request, app: &Arc<App>, mail: &Mail) {
    let url = request.url().to_string();
    let kind = |mime: &str| Header::from_bytes("Content-Type", mime).unwrap();
    let done = if let Some(name) = url.strip_prefix("/call/") {
        let mut body = String::new();
        let _ = request.as_reader().read_to_string(&mut body);
        let args = serde_json::from_str(&body).unwrap_or(Value::Null);
        let reply = match app.handle(name, args) {
            Ok(value) => json!({ "ok": value }),
            Err(why) => json!({ "error": why }),
        };
        request.respond(Response::from_string(reply.to_string()).with_header(kind("application/json")))
    } else if let Some(had) = url.strip_prefix("/events").filter(|_| *request.method() == Method::Get) {
        let events = mail.events.lock().unwrap();
        // A new page starts from now.
        let had = had.strip_prefix("?had=").and_then(|n| n.parse().ok()).unwrap_or(events.len());
        let wait = if url == "/events" { 0 } else { 20 };
        let (events, _) =
            mail.arrived.wait_timeout_while(events, Duration::from_secs(wait), |e| e.len() <= had).unwrap();
        let new = json!({ "had": events.len(), "events": events.get(had..).unwrap_or_default() }).to_string();
        drop(events);
        request.respond(Response::from_string(new).with_header(kind("application/json")))
    } else if let Some(picture) =
        url.strip_prefix("/picture/").and_then(|p| app.picture(p.split('?').next().unwrap_or(p)))
    {
        request.respond(Response::from_data(picture.bytes.to_vec()).with_header(kind(picture.mime)))
    } else if let Some((mime, bytes)) = built(&url) {
        request.respond(Response::from_data(bytes).with_header(kind(mime)))
    } else {
        request.respond(Response::from_string("").with_status_code(404))
    };
    // The browser may have stopped listening, which is its business.
    let _ = done;
}

/// A file of the built interface.
fn built(url: &str) -> Option<(&'static str, Vec<u8>)> {
    let name = if url == "/" { "index.html" } else { url.strip_prefix('/')? };
    if name.contains("..") {
        return None;
    }
    let mime = match name.rsplit_once('.')?.1 {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript",
        "css" => "text/css",
        "woff2" => "font/woff2",
        _ => return None,
    };
    Some((mime, std::fs::read(std::path::Path::new("dist").join(name)).ok()?))
}
