//! Short-lived browser sessions. The browser never receives the service token.
use axum::http::{
    HeaderMap, StatusCode,
    header::{COOKIE, HOST, ORIGIN},
    uri::Authority,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    net::IpAddr,
    time::{Duration, Instant},
};

const TTL: Duration = Duration::from_hours(8);
const WINDOW: Duration = Duration::from_secs(60);
const MAX_FAILURES: u8 = 10;
const MAX_SESSIONS: usize = 1024;
const COOKIE_NAME: &str = "giro_session";

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Demo,
    Enfermagem,
    Gestao,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Login {
    role: Role,
    password: String,
}

#[derive(Clone)]
pub struct Session {
    pub role: Role,
    pub actor: String,
    id: String,
    origin: String,
    expires: Instant,
}

impl Session {
    pub fn can_operate(&self) -> bool {
        matches!(self.role, Role::Demo | Role::Enfermagem)
    }

    pub fn can_demo(&self, action: Option<&str>) -> bool {
        self.role == Role::Demo || (self.role == Role::Enfermagem && action == Some("badge"))
    }

    pub fn cookie(&self, clear: bool) -> String {
        let secure = if self.origin.starts_with("https://") {
            "; Secure"
        } else {
            ""
        };
        let (id, age) = if clear {
            ("", 0)
        } else {
            (self.id.as_str(), TTL.as_secs())
        };
        format!("{COOKIE_NAME}={id}; HttpOnly; SameSite=Strict; Path=/api; Max-Age={age}{secure}")
    }
}

pub struct Auth {
    passwords: [Option<[u8; 32]>; 3],
    sessions: HashMap<String, Session>,
    failures: HashMap<IpAddr, (Instant, u8)>,
}

fn cookie_id(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(name, id)| (name == COOKIE_NAME && id.len() == 64).then_some(id))
}

// A TLS proxy must preserve Host. Ignore client-supplied forwarding headers.
fn checked_origin(headers: &HeaderMap) -> Option<&str> {
    let origin = headers.get(ORIGIN)?.to_str().ok()?;
    let host = headers.get(HOST)?.to_str().ok()?;
    let (scheme, authority) = origin.split_once("://")?;
    if !authority.eq_ignore_ascii_case(host) {
        return None;
    }
    let parsed = host.parse::<Authority>().ok()?;
    let local = matches!(parsed.host(), "localhost" | "127.0.0.1" | "[::1]");
    (scheme == "https" || (scheme == "http" && local)).then_some(origin)
}

impl Auth {
    pub fn from_env() -> Self {
        let passwords = [
            "GIRO_PASSWORD_DEMO",
            "GIRO_PASSWORD_ENFERMAGEM",
            "GIRO_PASSWORD_GESTAO",
        ]
        .map(|key| {
            std::env::var(key)
                .ok()
                .filter(|p| !p.is_empty())
                .map(|p| Sha256::digest(p.as_bytes()).into())
        });
        Self {
            passwords,
            sessions: HashMap::new(),
            failures: HashMap::new(),
        }
    }

    pub fn login(
        &mut self,
        headers: &HeaderMap,
        peer: IpAddr,
        login: &Login,
        now: Instant,
    ) -> Result<Session, StatusCode> {
        let origin = checked_origin(headers).ok_or(StatusCode::FORBIDDEN)?;
        self.failures.retain(|_, (until, _)| *until > now);
        if self
            .failures
            .get(&peer)
            .is_some_and(|(_, count)| *count >= MAX_FAILURES)
        {
            return Err(StatusCode::TOO_MANY_REQUESTS);
        }
        let digest = Sha256::digest(login.password.as_bytes());
        let valid = self.passwords[login.role as usize].is_some_and(|expected| {
            expected
                .iter()
                .zip(&digest)
                .fold(0u8, |diff, (a, b)| diff | (a ^ b))
                == 0
        });
        if !valid {
            self.failures.entry(peer).or_insert((now + WINDOW, 0)).1 += 1;
            return Err(StatusCode::UNAUTHORIZED);
        }
        self.sessions.retain(|_, session| session.expires > now);
        if let Some(id) = cookie_id(headers) {
            self.sessions.remove(id);
        }
        if self.sessions.len() >= MAX_SESSIONS {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
        let mut public_id = [0u8; 8];
        let mut secret = [0u8; 32];
        File::open("/dev/urandom")
            .and_then(|mut f| {
                f.read_exact(&mut public_id)?;
                f.read_exact(&mut secret)
            })
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let role = match login.role {
            Role::Demo => "demo",
            Role::Enfermagem => "enfermagem",
            Role::Gestao => "gestao",
        };
        // A separate public identifier links audit events, never the cookie.
        let session = Session {
            actor: format!("{role}-{:016x}", u64::from_be_bytes(public_id)),
            role: login.role,
            id: format!("{:x}", Sha256::digest(secret)),
            origin: origin.to_owned(),
            expires: now + TTL,
        };
        self.sessions.insert(session.id.clone(), session.clone());
        Ok(session)
    }

    pub fn authenticate(
        &self,
        headers: &HeaderMap,
        token: &str,
        require_origin: bool,
        now: Instant,
    ) -> Result<Session, StatusCode> {
        if giro_wire::authorized(headers, token) {
            return Ok(Session {
                role: Role::Demo,
                actor: "api".into(),
                id: String::new(),
                origin: String::new(),
                expires: now,
            });
        }
        let session = cookie_id(headers)
            .and_then(|id| self.sessions.get(id))
            .filter(|session| session.expires > now)
            .ok_or(StatusCode::UNAUTHORIZED)?;
        if require_origin && checked_origin(headers) != Some(session.origin.as_str()) {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok(session.clone())
    }

    pub fn active(&self, session: &Session, now: Instant) -> bool {
        session.id.is_empty() || (session.expires > now && self.sessions.contains_key(&session.id))
    }

    pub fn logout(&mut self, session: &Session) {
        self.sessions.remove(&session.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::header::AUTHORIZATION;

    const PEER: IpAddr = IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);

    fn auth() -> Auth {
        Auth {
            passwords: ["alpha", "beta", "gamma"].map(|p| Some(Sha256::digest(p).into())),
            sessions: HashMap::new(),
            failures: HashMap::new(),
        }
    }

    fn browser() -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(HOST, "giro.example".parse().unwrap());
        headers.insert(ORIGIN, "https://giro.example".parse().unwrap());
        headers
    }

    fn demo() -> Login {
        Login {
            role: Role::Demo,
            password: "alpha".into(),
        }
    }

    #[test]
    fn permissions_and_passwords_are_role_specific() {
        let mut auth = auth();
        let now = Instant::now();
        for (role, password, commands, badge, faults) in [
            (Role::Demo, "alpha", true, true, true),
            (Role::Enfermagem, "beta", true, true, false),
            (Role::Gestao, "gamma", false, false, false),
        ] {
            let login = Login {
                role,
                password: password.into(),
            };
            let session = auth.login(&browser(), PEER, &login, now).unwrap();
            assert_eq!(session.can_operate(), commands);
            assert_eq!(session.can_demo(Some("badge")), badge);
            assert_eq!(session.can_demo(Some("restart_server")), faults);
            assert_eq!(session.can_demo(Some("reset")), faults);
            assert_eq!(session.can_demo(None), faults);
        }
        let invalid = Login {
            role: Role::Demo,
            password: "beta".into(),
        };
        assert!(matches!(
            auth.login(&browser(), PEER, &invalid, now),
            Err(StatusCode::UNAUTHORIZED)
        ));
    }

    #[test]
    fn browser_cookie_rotates_and_expires_even_on_open_streams() {
        let mut auth = auth();
        let mut headers = browser();
        let now = Instant::now();
        let old = auth.login(&headers, PEER, &demo(), now).unwrap();
        let cookie = old.cookie(false);
        for flag in [
            "HttpOnly",
            "SameSite=Strict",
            "Secure",
            "Path=/api",
            "Max-Age=28800",
        ] {
            assert!(cookie.contains(flag));
        }
        assert!(!cookie.contains(&old.actor));
        headers.insert(COOKIE, cookie.split(';').next().unwrap().parse().unwrap());
        assert!(auth.authenticate(&headers, "api", true, now).is_ok());
        let current = auth.login(&headers, PEER, &demo(), now).unwrap();
        assert_ne!(current.actor, old.actor);
        assert!(!auth.active(&old, now));
        assert!(auth.authenticate(&headers, "api", false, now).is_err());
        assert!(auth.active(&current, now));
        assert!(!auth.active(&current, now + TTL));
        auth.logout(&current);
        assert!(!auth.active(&current, now));
        assert!(current.cookie(true).contains("Max-Age=0"));
    }

    #[test]
    fn writes_and_socket_require_origin_but_bearer_still_works() {
        let mut auth = auth();
        let mut headers = browser();
        let now = Instant::now();
        let session = auth.login(&headers, PEER, &demo(), now).unwrap();
        headers.insert(
            COOKIE,
            format!("other=x; {COOKIE_NAME}={}", session.id)
                .parse()
                .unwrap(),
        );
        headers.remove(ORIGIN);
        assert!(auth.authenticate(&headers, "api", false, now).is_ok());
        assert!(matches!(
            auth.authenticate(&headers, "api", true, now),
            Err(StatusCode::FORBIDDEN)
        ));
        for origin in ["https://different.example", "http://giro.example", "null"] {
            headers.insert(ORIGIN, origin.parse().unwrap());
            assert!(matches!(
                auth.login(&headers, PEER, &demo(), now),
                Err(StatusCode::FORBIDDEN)
            ));
            assert!(matches!(
                auth.authenticate(&headers, "api", true, now),
                Err(StatusCode::FORBIDDEN)
            ));
        }
        let mut bearer = HeaderMap::new();
        bearer.insert(AUTHORIZATION, "Bearer api".parse().unwrap());
        let api = auth.authenticate(&bearer, "api", true, now).unwrap();
        assert_eq!(api.actor, "api");
        assert!(api.can_demo(None));
    }

    #[test]
    fn local_http_requires_matching_port() {
        let mut headers = HeaderMap::new();
        headers.insert(HOST, "127.0.0.1:18080".parse().unwrap());
        headers.insert(ORIGIN, "http://127.0.0.1:18081".parse().unwrap());
        assert_eq!(checked_origin(&headers), None);
        headers.insert(ORIGIN, "http://127.0.0.1:18080".parse().unwrap());
        let session = auth()
            .login(&headers, PEER, &demo(), Instant::now())
            .unwrap();
        assert!(!session.cookie(false).contains("Secure"));
    }

    #[test]
    fn failed_login_limit_is_per_peer_and_expires() {
        let mut auth = auth();
        let now = Instant::now();
        let invalid = Login {
            role: Role::Demo,
            password: String::new(),
        };
        for _ in 0..MAX_FAILURES {
            assert!(matches!(
                auth.login(&browser(), PEER, &invalid, now),
                Err(StatusCode::UNAUTHORIZED)
            ));
        }
        assert!(matches!(
            auth.login(&browser(), PEER, &demo(), now),
            Err(StatusCode::TOO_MANY_REQUESTS)
        ));
        let other = IpAddr::V6(std::net::Ipv6Addr::LOCALHOST);
        assert!(auth.login(&browser(), other, &demo(), now).is_ok());
        assert!(auth.login(&browser(), PEER, &demo(), now + WINDOW).is_ok());
    }
}
