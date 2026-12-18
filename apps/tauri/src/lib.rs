//! Tauri shell over the hosted web app (ADR 0011). The window opens the
//! server's own origin, so cookie sessions and Origin checks are unchanged.

use tauri::{App, Url, WebviewUrl, WebviewWindowBuilder};

mod native;
mod server;

const MAIN_WINDOW: &str = "main";

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    native::register(tauri::Builder::default())
        .setup(|app| {
            let origin = server::origin(server::CONFIGURED)?;
            native::grant(app, &origin, MAIN_WINDOW)?;
            open_main_window(app, origin)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running the Fitness Tracker app");
}

fn open_main_window(app: &App, origin: Url) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(app, MAIN_WINDOW, WebviewUrl::External(origin))
        .initialization_script(native::ADVERTISEMENT);
    // Phone-shaped by default: the UI is mobile-first.
    #[cfg(desktop)]
    let window = window
        .title("Fitness Tracker")
        .inner_size(480.0, 900.0)
        .min_inner_size(360.0, 560.0);
    window.build()?;
    Ok(())
}
