fn main() {
    // An optional built-in server origin (see src/server.rs).
    println!("cargo:rerun-if-env-changed=TRACKER_APP_URL");
    tauri_build::build();
}
