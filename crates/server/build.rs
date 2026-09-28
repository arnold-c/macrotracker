fn main() {
    // RustEmbed reads web/build at compile time. Track that directory so
    // rebuilding the frontend never leaves an older UI in a fresh binary.
    if std::env::var_os("CARGO_FEATURE_WEB").is_some() {
        println!("cargo:rerun-if-changed=../../web/build");
    }
}
