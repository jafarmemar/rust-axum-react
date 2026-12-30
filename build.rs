use std::{env, process::Command};

fn main() {
    for source in [
        "frontend",
        "templates",
        "scripts/embed.mjs",
        "vite.config.js",
        "config.json",
        "package.json",
        "package-lock.json",
    ] {
        println!("cargo:rerun-if-changed={source}");
    }
    let status = Command::new("node")
        .arg("scripts/embed.mjs")
        .arg(env::var_os("OUT_DIR").unwrap())
        .status()
        .expect("install Node.js and run npm ci before building");
    assert!(
        status.success(),
        "Vite build failed. Run npm ci and check the frontend."
    );
}
