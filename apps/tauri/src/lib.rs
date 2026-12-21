//! Tauri shell over a hosted Macro Tracker server (ADR 0011, ADR 0013).
//! The window starts on the bundled setup page (`dist/index.html`), which
//! opens the chosen server's own origin, so cookie sessions and Origin
//! checks are unchanged.

use std::{path::PathBuf, sync::Mutex};

use tauri::{App, AppHandle, Manager, State, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

mod native;
mod saved;
mod server;

const MAIN_WINDOW: &str = "main";

/// A server page navigates here to reopen the setup page and choose
/// another server (web/src/lib/ui/native-shell.ts). `.invalid` never
/// resolves, so nothing is requested if the shell does not intercept it.
const CHANGE_SERVER_HOST: &str = "change-server.invalid";

/// The setup page's URL, recorded when it first asks for the server,
/// since Tauri's local origin differs between platforms.
#[derive(Default)]
struct SetupPage(Mutex<Option<Url>>);

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    native::register(tauri::Builder::default())
        .manage(SetupPage::default())
        .invoke_handler(tauri::generate_handler![
            current_server,
            check_server,
            use_server
        ])
        .setup(|app| {
            // A malformed TRACKER_APP_URL fails here, not on first use.
            server::built_in()?;
            native::grant_setup(app.handle(), MAIN_WINDOW)?;
            open_main_window(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running the Macro Tracker app");
}

fn open_main_window(app: &App) -> tauri::Result<()> {
    let handle = app.handle().clone();
    let window = WebviewWindowBuilder::new(app, MAIN_WINDOW, WebviewUrl::App("index.html".into()))
        .initialization_script(native::ADVERTISEMENT)
        .on_navigation(move |url| {
            if url.host_str() != Some(CHANGE_SERVER_HOST) {
                return true;
            }
            show_setup_page(&handle);
            false
        });
    // Phone-shaped by default: the UI is mobile-first.
    #[cfg(desktop)]
    let window = window
        .title("Macro Tracker")
        .inner_size(480.0, 900.0)
        .min_inner_size(360.0, 560.0);
    window.build()?;
    Ok(())
}

/// Reopens the setup page with its server form showing.
fn show_setup_page(app: &AppHandle) {
    let page = app.state::<SetupPage>().0.lock().unwrap().clone();
    let (Some(mut page), Some(window)) = (page, app.get_webview_window(MAIN_WINDOW)) else {
        return;
    };
    page.set_query(Some("change"));
    // Called from the navigation handler, so navigate once it returns.
    tauri::async_runtime::spawn(async move {
        let _ = window.navigate(page);
    });
}

/// The server to open: the saved one, else the one built into the app.
/// Also records the setup page's URL for [`show_setup_page`].
#[tauri::command]
fn current_server(
    app: AppHandle,
    window: WebviewWindow,
    page: State<'_, SetupPage>,
) -> Option<String> {
    if let Ok(mut url) = window.url() {
        url.set_query(None);
        url.set_fragment(None);
        *page.0.lock().unwrap() = Some(url);
    }
    config_dir(&app)
        .ok()
        .and_then(|dir| saved::load(&dir))
        .or_else(|| server::built_in().ok().flatten())
        .map(|origin| display(&origin))
}

/// Checks a typed or scanned server address and returns its origin.
#[tauri::command]
fn check_server(input: String) -> Result<String, String> {
    server::from_input(&input).map(|origin| display(&origin))
}

/// Saves the server and grants it the native plugins. The setup page
/// then replaces itself with the server, so Back does not return to it.
#[tauri::command]
fn use_server(app: AppHandle, origin: String) -> Result<(), String> {
    let origin = server::origin(&origin)?;
    saved::store(&config_dir(&app)?, &origin)
        .map_err(|error| format!("Could not save the server: {error}"))?;
    native::grant_server(&app, &origin, MAIN_WINDOW).map_err(|error| error.to_string())
}

fn config_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map_err(|error| error.to_string())
}

/// The origin without a trailing slash, as people write it and as the
/// server's `TRACKER_AUTH_ORIGIN` is set.
fn display(origin: &Url) -> String {
    origin.origin().ascii_serialization()
}
