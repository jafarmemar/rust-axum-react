include!(concat!(env!("OUT_DIR"), "/defaults.rs"));
use serde::Deserialize;
use std::{
    env, fs, io,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::Path,
};

const USAGE: &str = "Usage: rust-axum-react [-p PORT | --port PORT | --port=PORT] (1-65535) or --hash-password (stdin)";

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

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(transparent)]
pub struct Workers(pub usize);

impl Workers {
    pub fn active(self, available: usize) -> usize {
        if self.0 == 0 {
            available
        } else {
            self.0.min(available)
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Routes {
    pub html: bool,
    pub api: bool,
    pub web_sockets: bool,
}

impl Default for Routes {
    fn default() -> Self {
        Self {
            html: FRONTEND,
            api: DEFAULT_API,
            web_sockets: DEFAULT_WS,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Runtime {
    #[serde(flatten)]
    routes: Routes,
    #[serde(default = "default_auth")]
    authentication: bool,
    #[serde(default = "loopback")]
    host: IpAddr,
    #[serde(default = "embedded_port")]
    port: u16,
    #[serde(default)]
    worker_threads: Workers,
}

fn default_auth() -> bool {
    DEFAULT_AUTH
}

fn loopback() -> IpAddr {
    IpAddr::V4(Ipv4Addr::LOCALHOST)
}

fn embedded_port() -> u16 {
    DEFAULT_PORT
}

impl Runtime {
    fn read(dir: &Path) -> Result<Self, &'static str> {
        // Deployed sibling file, packaged build/ or a local cargo run from target/{profile}.
        let parent = dir.parent();
        let project = if dir.ends_with("build") {
            parent
        } else if dir.ends_with("debug") || dir.ends_with("release") {
            parent
                .filter(|d| d.ends_with("target"))
                .and_then(Path::parent)
        } else {
            None
        };
        for location in std::iter::once(dir).chain(project) {
            match fs::read(location.join("config.json")) {
                Ok(data) => return serde_json::from_slice(&data).map_err(
                    |_| "invalid config.json: check host, port, workerThreads and feature switches",
                ),
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(_) => return Err("cannot read config.json"),
            }
        }
        Ok(Self {
            authentication: DEFAULT_AUTH,
            routes: Routes::default(),
            host: loopback(),
            port: DEFAULT_PORT,
            worker_threads: Workers::default(),
        })
    }
}

pub struct Config {
    pub bind: SocketAddr,
    pub vite: Option<u16>,
    pub demo_writes: bool,
}

pub struct Startup {
    pub config: Config,
    pub workers: Workers,
    pub authentication: bool,
    pub routes: Routes,
}

impl Config {
    pub fn from_env() -> Result<Option<Startup>, &'static str> {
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
        let cli = port_arg(&args)?;
        let exe = env::current_exe().map_err(|_| "cannot locate executable")?;
        let mut file = Runtime::read(exe.parent().ok_or("missing executable directory")?)?;
        file.routes.html &= FRONTEND;
        if !file.routes.html && !file.routes.api && !file.routes.web_sockets {
            return Err("enable at least one of html, api or webSockets");
        }
        if file.port == 0 {
            return Err("config.json needs a numeric port in 1-65535");
        }
        let port = cli.unwrap_or(file.port);
        let vite = if file.routes.html && cfg!(debug_assertions) {
            env::var("VITE_DEV")
                .ok()
                .map(|value| value.parse::<u16>())
                .transpose()
                .map_err(|_| "invalid VITE_DEV port")?
        } else {
            None
        };
        let bind = SocketAddr::new(file.host, port);
        Ok(Some(Startup {
            config: Self {
                bind,
                vite,
                demo_writes: env::var("DEMO_WRITES").as_deref() == Ok("1"),
            },
            workers: file.worker_threads,
            authentication: file.authentication,
            routes: file.routes,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workers_use_available_capacity_and_validate_configuration() {
        for (requested, active) in [(0, 8), (1, 1), (2, 2), (3, 3), (4, 4), (7, 7), (999, 8)] {
            assert_eq!(Workers(requested).active(8), active);
        }
        assert_eq!(Workers(0).active(1), 1);
        assert_eq!(
            serde_json::from_str::<Runtime>(r#"{"port":3000}"#)
                .unwrap()
                .worker_threads
                .0,
            0
        );
        for value in ["-1", "1.5", "true", "null", r#""2""#] {
            assert!(
                serde_json::from_str::<Runtime>(&format!(r#"{{"workerThreads":{value}}}"#))
                    .is_err()
            );
        }
    }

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
