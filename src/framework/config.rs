use crate::framework::assets::DEFAULT_PORT;
use std::{
    env,
    net::{Ipv4Addr, SocketAddr},
};

pub struct Config {
    pub bind: SocketAddr,
    pub vite: Option<u16>,
    pub demo_writes: bool,
}

impl Config {
    pub fn from_env() -> Result<Self, &'static str> {
        let vite = if cfg!(debug_assertions) {
            env::var("VITE_DEV")
                .ok()
                .map(|value| value.parse::<u16>())
                .transpose()
                .map_err(|_| "invalid VITE_DEV port")?
        } else {
            None
        };
        Ok(Self {
            bind: (Ipv4Addr::LOCALHOST, DEFAULT_PORT).into(),
            vite,
            demo_writes: env::var("DEMO_WRITES").as_deref() == Ok("1"),
        })
    }
}
