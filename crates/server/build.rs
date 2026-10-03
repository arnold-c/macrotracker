use std::{env, path::PathBuf, process::Command};

fn main() {
    if env::var_os("CARGO_FEATURE_WEB").is_none() {
        return;
    }
    let web = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("Cargo manifest directory"))
        .join("../../web");
    for path in [
        "src",
        "package.json",
        "yarn.lock",
        ".yarnrc.yml",
        "svelte.config.js",
        "vite.config.ts",
        "tsconfig.json",
    ] {
        println!("cargo:rerun-if-changed={}", web.join(path).display());
    }
    if web.join("static").exists() {
        println!("cargo:rerun-if-changed={}", web.join("static").display());
    }
    if !web.join("node_modules").exists() {
        panic!("install web dependencies first: run corepack yarn install from web/");
    }
    let status = Command::new("corepack")
        .current_dir(&web)
        .args(["yarn", "build"])
        .status()
        .expect("corepack is required for the web build");
    assert!(status.success(), "SvelteKit build failed");
}
