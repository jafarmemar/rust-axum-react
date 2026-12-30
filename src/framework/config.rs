use crate::framework::assets::DEFAULT_PORT;
use serde::Deserialize;
use std::{
    env, fs, io,
    net::{Ipv4Addr, SocketAddr},
    path::Path,
};

const USAGE: &str = "Usage: rust-axum-react [-p PORT | --port PORT | --port=PORT] (1-65535)";

fn port_arg(args: &[String]) -> Result<Option<u16>, &'static str> {
    let value = match args {
        [] => return Ok(None),
        [flag, value] if flag == "-p" || flag == "--port" => value.as_str(),
        [arg] => arg
            .strip_prefix("--port=")
            .or_else(|| arg.strip_prefix("-p="))
            .or_else(|| arg.strip_prefix("-p"))
            .ok_or(USAGE)?,
        _ => return Err(USAGE),
    };
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return Err(USAGE);
    }
    value
        .parse::<u16>()
        .ok()
        .filter(|&p| p > 0)
        .map(Some)
        .ok_or(USAGE)
}

// Only inspect known deployment locations. The caller's working directory may be unrelated.
fn configured_port(dir: &Path) -> Result<u16, &'static str> {
    #[derive(Deserialize)]
    struct Port {
        port: u16,
    }
    let project = dir.parent().filter(|_| dir.ends_with("build"));
    for location in std::iter::once(dir).chain(project) {
        match fs::read(location.join("config.json")) {
            Ok(data) => {
                return serde_json::from_slice::<Port>(&data)
                    .ok()
                    .map(|config| config.port)
                    .filter(|&p| p > 0)
                    .ok_or("config.json needs a numeric port in 1-65535");
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => return Err("cannot read config.json"),
        }
    }
    Ok(DEFAULT_PORT)
}

pub struct Config {
    pub bind: SocketAddr,
    pub vite: Option<u16>,
    pub demo_writes: bool,
}

impl Config {
    pub fn from_env() -> Result<Option<Self>, &'static str> {
        let args = env::args_os()
            .skip(1)
            .map(|s| s.into_string().map_err(|_| USAGE))
            .collect::<Result<Vec<_>, _>>()?;
        if matches!(args.as_slice(), [flag] if flag == "--help" || flag == "-h") {
            println!("{USAGE}");
            return Ok(None);
        }
        if matches!(args.as_slice(), [flag] if flag == "--version" || flag == "-V") {
            println!("rust-axum-react {}", env!("CARGO_PKG_VERSION"));
            return Ok(None);
        }
        let port = match port_arg(&args)? {
            Some(port) => port,
            None => {
                let exe = env::current_exe().map_err(|_| "cannot locate executable")?;
                configured_port(exe.parent().ok_or("missing executable directory")?)?
            }
        };
        let vite = if cfg!(debug_assertions) {
            env::var("VITE_DEV")
                .ok()
                .map(|value| value.parse::<u16>())
                .transpose()
                .map_err(|_| "invalid VITE_DEV port")?
        } else {
            None
        };
        Ok(Some(Self {
            bind: (Ipv4Addr::LOCALHOST, port).into(),
            vite,
            demo_writes: env::var("DEMO_WRITES").as_deref() == Ok("1"),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_flags_allow_only_one_nonzero_port() {
        let parse =
            |s: &str| port_arg(&s.split_whitespace().map(str::to_owned).collect::<Vec<_>>());
        assert_eq!(parse(""), Ok(None));
        for flag in ["-p 8080", "--port 8080", "--port=8080", "-p8080", "-p=8080"] {
            assert_eq!(parse(flag), Ok(Some(8080)));
        }
        assert_eq!(parse("-p 65535"), Ok(Some(65535)));
        for bad in [
            "-p",
            "-p 0",
            "--port=",
            "-p -1",
            "--port x",
            "--port=65536",
            "-p 1 -p 2",
            "--host 42",
        ] {
            assert!(parse(bad).is_err());
        }
    }
}
