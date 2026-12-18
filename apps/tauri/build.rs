fn main() {
    // The server origin is compiled in (see src/server.rs).
    println!("cargo:rerun-if-env-changed=TRACKER_APP_URL");
    tauri_build::build();
}
