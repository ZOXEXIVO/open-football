use axum::http::{HeaderMap, header::COOKIE};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as BASE64};
use getrandom::fill;
use hashlink::LinkedHashMap;
use hmac::{Hmac, KeyInit, Mac};
use parking_lot::Mutex;
use sha2::Sha256;
use std::env::{self, VarError};
use std::net::IpAddr;
use std::time::{Duration, Instant};

const COOKIE_NAME: &str = "of_monitor";
const LIFETIME: Duration = Duration::from_secs(8 * 60 * 60);
const WINDOW: Duration = Duration::from_secs(5 * 60);
const ATTEMPTS: u8 = 5;
const MAX_CLIENTS: usize = 8192;
const MAX_SESSIONS: usize = 128;

type Signature = Hmac<Sha256>;

pub(super) struct Auth {
    signer: Signature,
    credentials: [u8; 32],
    state: Mutex<LoginState>,
}

#[derive(Default)]
struct LoginState {
    sessions: LinkedHashMap<String, Instant>,
    attempts: LinkedHashMap<IpAddr, (Instant, u8)>,
}

pub(super) enum LoginError {
    Invalid,
    Limited(u64),
}

impl LoginState {
    fn expire(&mut self, now: Instant) {
        while self
            .sessions
            .front()
            .is_some_and(|(_, until)| *until <= now)
        {
            self.sessions.pop_front();
        }
        while self
            .attempts
            .front()
            .is_some_and(|(_, (until, _))| *until <= now)
        {
            self.attempts.pop_front();
        }
    }

    fn check(&self, ip: IpAddr, now: Instant) -> Result<(), LoginError> {
        if let Some(&(until, count)) = self.attempts.get(&ip) {
            if count >= ATTEMPTS {
                return Err(LoginError::Limited((until - now).as_secs() + 1));
            }
        } else if self.attempts.len() >= MAX_CLIENTS {
            return Err(LoginError::Limited(WINDOW.as_secs()));
        }
        Ok(())
    }
}

impl Auth {
    pub(super) fn from_env() -> Self {
        let user = Self::setting("MONITORING_USER");
        let password = Self::setting("MONITORING_PASSWORD");
        Self::new(&user, &password)
    }

    fn setting(name: &str) -> String {
        match env::var(name) {
            Ok(value) if !value.is_empty() => value,
            Err(VarError::NotPresent) => "admin".into(),
            _ => panic!("{name} must be a non-empty UTF-8 string"),
        }
    }

    pub(super) fn new(user: &str, password: &str) -> Self {
        let signer = Signature::new_from_slice(&Self::random()).expect("HMAC key length");
        let credentials = Self::credentials(&signer, user, password)
            .finalize()
            .into_bytes()
            .into();
        Self {
            signer,
            credentials,
            state: Mutex::default(),
        }
    }

    fn random() -> [u8; 32] {
        let mut bytes = [0; 32];
        fill(&mut bytes).expect("OS randomness for monitoring sessions");
        bytes
    }

    fn credentials(key: &Signature, user: &str, password: &str) -> Signature {
        let mut mac = key.clone();
        mac.update(b"login\0");
        mac.update(&user.len().to_be_bytes());
        mac.update(user.as_bytes());
        mac.update(password.as_bytes());
        mac
    }

    fn mac(&self, purpose: &[u8], id: &str) -> Signature {
        let mut mac = self.signer.clone();
        mac.update(purpose);
        mac.update(id.as_bytes());
        mac
    }

    fn sign(&self, purpose: &[u8], id: &str) -> String {
        BASE64.encode(self.mac(purpose, id).finalize().into_bytes())
    }

    fn valid(&self, purpose: &[u8], id: &str, proof: &str) -> bool {
        proof.len() == 43
            && BASE64
                .decode(proof)
                .is_ok_and(|tag| self.mac(purpose, id).verify_slice(&tag).is_ok())
    }

    pub(super) fn login(
        &self,
        ip: IpAddr,
        user: &str,
        password: &str,
    ) -> Result<String, LoginError> {
        let mut state = self.state.lock();
        let now = Instant::now();
        state.expire(now);
        state.check(ip, now)?;
        if Self::credentials(&self.signer, user, password)
            .verify_slice(&self.credentials)
            .is_err()
        {
            state.attempts.entry(ip).or_insert((now + WINDOW, 0)).1 += 1;
            return Err(LoginError::Invalid);
        }
        state.attempts.remove(&ip);
        if state.sessions.len() >= MAX_SESSIONS {
            state.sessions.pop_front();
        }
        let id = BASE64.encode(Self::random());
        state.sessions.insert(id.clone(), now + LIFETIME);
        Ok(format!("{}.{}", id, self.sign(b"session\0", &id)))
    }

    pub(super) fn session<'a>(&self, headers: &'a HeaderMap) -> Option<&'a str> {
        let cookie = headers
            .get_all(COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|line| line.split(';'))
            .filter_map(|part| part.trim().split_once('='))
            .find_map(|(name, value)| (name == COOKIE_NAME).then_some(value))?;
        let (id, tag) = cookie.split_once('.')?;
        if id.len() != 43 || !self.valid(b"session\0", id, tag) {
            return None;
        }
        self.state
            .lock()
            .sessions
            .get(id)
            .is_some_and(|expires| *expires > Instant::now())
            .then_some(id)
    }

    pub(super) fn csrf(&self, id: &str) -> String {
        self.sign(b"form\0", id)
    }

    pub(super) fn authorize<'a>(&self, headers: &'a HeaderMap, csrf: &str) -> Option<&'a str> {
        self.session(headers)
            .filter(|id| self.valid(b"form\0", id, csrf))
    }

    pub(super) fn logout(&self, id: &str) {
        self.state.lock().sessions.remove(id);
    }

    pub(super) fn expire(&self, now: Instant) {
        self.state.lock().expire(now);
    }

    pub(super) fn cookie(value: &str, secure: bool) -> String {
        let age = if value.is_empty() {
            0
        } else {
            LIFETIME.as_secs()
        };
        let suffix = if secure { "; Secure" } else { "" };
        format!(
            "{COOKIE_NAME}={value}; Path=/monitoring; HttpOnly; SameSite=Strict; Max-Age={age}{suffix}"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn tampered_signed_out_expired_and_previous_boot_sessions_are_rejected() {
        let auth = Auth::new("admin", "admin");
        let login = || {
            auth.login(Ipv4Addr::LOCALHOST.into(), "admin", "admin")
                .ok()
                .unwrap()
        };
        let headers = |token: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(
                COOKIE,
                format!("other=one; {COOKIE_NAME}={token}").parse().unwrap(),
            );
            headers
        };
        let token = login();
        let valid = headers(&token);
        let id = auth.session(&valid).unwrap();
        let other = login();
        let tampered = format!("{id}.{}", other.split_once('.').unwrap().1);
        assert!(auth.session(&headers(&tampered)).is_none());
        assert!(auth.authorize(&headers(&other), &auth.csrf(id)).is_none());
        assert!(Auth::new("admin", "admin").session(&valid).is_none());
        auth.logout(id);
        assert!(auth.session(&valid).is_none());
        auth.expire(Instant::now() + LIFETIME);
        assert!(auth.session(&headers(&other)).is_none());
    }

    #[test]
    fn cooldown_ends_without_another_login_attempt() {
        let auth = Auth::new("admin", "admin");
        let ip = Ipv4Addr::LOCALHOST.into();
        for _ in 0..ATTEMPTS {
            assert!(matches!(
                auth.login(ip, "admin", "wrong"),
                Err(LoginError::Invalid)
            ));
        }
        assert!(matches!(
            auth.login(ip, "admin", "admin"),
            Err(LoginError::Limited(_))
        ));
        auth.expire(Instant::now() + WINDOW);
        assert!(auth.login(ip, "admin", "admin").is_ok());
    }
}
