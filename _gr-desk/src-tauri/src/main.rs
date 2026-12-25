//! The window around the app. Everything it does is in `gr-desk-core`.

// Without this Windows opens a console beside the window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use gr_desk_core::app::{App, Cameras};
use serde_json::Value;
use std::sync::Arc;
use tauri::http::{header, Response, StatusCode};
use tauri::{async_runtime, Emitter, Manager, State};

/// Every request from the interface. A camera can take its time to answer, so
/// the work is done away from the window.
#[tauri::command]
async fn call(app: State<'_, Arc<App>>, name: String, args: Value) -> Result<Value, String> {
    let app = app.inner().clone();
    async_runtime::spawn_blocking(move || app.handle(&name, args)).await.map_err(|e| e.to_string())?
}

#[cfg(target_os = "macos")]
fn cameras() -> Box<dyn Cameras> {
    match gr_desk_core::source::usb_mac::MacCameras::start() {
        Some(cameras) => Box::new(cameras),
        None => Box::new(gr_desk_core::app::NoCameras),
    }
}

#[cfg(windows)]
fn cameras() -> Box<dyn Cameras> {
    Box::new(gr_desk_core::source::usb_windows::WindowsCameras)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn cameras() -> Box<dyn Cameras> {
    Box::new(gr_desk_core::app::NoCameras)
}

/// `gr://localhost/small%2F1%2F20`: a picture, by its address in the core.
fn picture(app: Option<Arc<App>>, path: &str) -> Response<Vec<u8>> {
    let path = path.replace("%2F", "/").replace("%2f", "/");
    let found = app.and_then(|a| a.picture(&path));
    let (status, mime, bytes) = match found {
        Some(p) => (StatusCode::OK, p.mime, p.bytes.to_vec()),
        None => (StatusCode::NOT_FOUND, "text/plain", Vec::new()),
    };
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        // The recipe preview reads the pixels, which a page may only do with
        // pictures that allow it.
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CACHE_CONTROL, "no-store")
        .body(bytes)
        .expect("a well-formed answer")
}

fn main() {
    let builder = tauri::Builder::default();
    // Two copies of the app would write over each other's files.
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }));
    builder
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("gr", |context, request, reply| {
            let app = context.app_handle().try_state::<Arc<App>>().map(|a| a.inner().clone());
            let path = request.uri().path().to_string();
            async_runtime::spawn_blocking(move || reply.respond(picture(app, &path)));
        })
        .setup(|app| {
            let window = app.handle().clone();
            let core = App::new(
                app.path().app_data_dir()?,
                cameras(),
                Box::new(move |event| {
                    let _ = window.emit("core", event);
                }),
            )?;
            core.watch();
            app.manage(core);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call])
        .run(tauri::generate_context!())
        .expect("the window opens");
}
