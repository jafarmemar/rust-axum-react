use std::{env, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=config.json");
    let out = env::var_os("OUT_DIR").unwrap();
    let config: serde_json::Value =
        serde_json::from_slice(&std::fs::read("config.json").unwrap()).unwrap();
    let flag = |name: &str| match config.get(name) {
        None => true,
        Some(serde_json::Value::Bool(b)) => *b,
        _ => panic!("expected boolean feature flag {name}"),
    };
    let html = flag("html") && env::var_os("CARGO_FEATURE_FRONTEND").is_some();
    let port = config["port"]
        .as_u64()
        .filter(|n| (1..=65535).contains(n))
        .expect("invalid port");
    let dir = std::path::Path::new(&out);
    std::fs::write(
        dir.join("defaults.rs"),
        format!(
            "pub const DEFAULT_PORT: u16 = {port};
         pub const FRONTEND: bool = {html};
         const DEFAULT_AUTH: bool = {};
         const DEFAULT_API: bool = {};
         const DEFAULT_WS: bool = {};",
            flag("authentication"),
            flag("api"),
            flag("webSockets")
        ),
    )
    .unwrap();
    println!("cargo:rustc-check-cfg=cfg(bundled_html)");
    if !html {
        return;
    }
    println!("cargo:rustc-cfg=bundled_html");
    for source in [
        "frontend",
        "templates",
        "scripts/embed.mjs",
        "vite.config.js",
        "package.json",
        "package-lock.json",
    ] {
        println!("cargo:rerun-if-changed={source}");
    }
    let status = Command::new("node")
        .arg("scripts/embed.mjs")
        .arg(out)
        .status()
        .expect("install Node.js and run npm ci before building");
    assert!(
        status.success(),
        "Vite build failed. Run npm ci and check the frontend."
    );
}
