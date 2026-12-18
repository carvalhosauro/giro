//! Shared transport settings for the local ward and its simulated edge nodes.
use axum::http::{HeaderMap, header::AUTHORIZATION};
use rumqttc::{AsyncClient, EventLoop, LastWill, MqttOptions, QoS, Transport};
use rustls as _;
use std::{
    fs,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[must_use]
pub fn env(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.into())
}

/// # Errors
/// The bootstrap provisions ten separate client certificates.
pub fn beds() -> Result<u8> {
    let n = env("GIRO_BEDS", "10").parse()?;
    if !(1..=10).contains(&n) {
        return Err("GIRO_BEDS deve estar entre 1 e 10".into());
    }
    Ok(n)
}

/// # Errors
/// Fail closed when no usable bearer credential has been provisioned.
pub fn token() -> Result<String> {
    let token = std::env::var("GIRO_TOKEN")?;
    if token.len() < 32 || !token.bytes().all(|c| c.is_ascii_graphic()) {
        return Err("GIRO_TOKEN inválido. Execute scripts/bootstrap.sh".into());
    }
    Ok(token)
}

#[must_use]
pub fn authorized(headers: &HeaderMap, token: &str) -> bool {
    let Some(value) = headers
        .get(AUTHORIZATION)
        .and_then(|h| h.as_bytes().strip_prefix(b"Bearer "))
    else {
        return false;
    };
    !token.is_empty()
        && value.len() == token.len()
        && value
            .iter()
            .zip(token.bytes())
            .fold(0u8, |diff, (a, b)| diff | (a ^ b))
            == 0
}

#[must_use]
pub fn topic(bed: &str, kind: &str) -> String {
    format!("giro/v1/uti/{bed}/{kind}")
}

#[must_use]
pub fn now_ms() -> u64 {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
}

/// Open a mutually authenticated MQTT client. The caller drives its event loop.
///
/// # Errors
/// Invalid identities and missing certificates fail before connecting.
pub fn connect(id: &str, host: &str, port: u16) -> Result<(AsyncClient, EventLoop)> {
    let server = id == "server";
    if !server && !(1..=beds()?).any(|n| id == format!("bed-{n:02}")) {
        return Err("Identidade MQTT desconhecida".into());
    }
    let folder = PathBuf::from(env(
        "GIRO_CERTS",
        if server { ".giro/server" } else { ".giro/sim" },
    ));
    // Enable the ring provider for rumqttc through Cargo feature unification.
    let mut opts = MqttOptions::new(id, host, port);
    let tls = Transport::tls(
        fs::read(folder.join("ca.crt"))?,
        Some((
            fs::read(folder.join(format!("{id}.crt")))?,
            fs::read(folder.join(format!("{id}.key")))?,
        )),
        None,
    );
    opts.set_transport(tls)
        .set_clean_session(!server)
        .set_keep_alive(Duration::from_secs(5));
    if !server {
        opts.set_last_will(LastWill::new(
            topic(id, "status"),
            "offline",
            QoS::AtLeastOnce,
            true,
        ));
    }
    Ok(AsyncClient::new(opts, 512))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requires_exact_bearer() {
        let mut headers = HeaderMap::new();
        assert!(!authorized(&headers, "secret"));
        headers.insert(AUTHORIZATION, "Bearer secret".parse().unwrap());
        assert!(authorized(&headers, "secret"));
        assert!(!authorized(&headers, "secreT"));
        assert!(!authorized(&headers, "secret2"));
    }
}
