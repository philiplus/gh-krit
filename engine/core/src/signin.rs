//! Sign-in with a browser: GitHub's device flow for the gh-krit GitHub App. It needs no secret,
//! and neither does renewing the token, which GitHub makes expire after eight hours.

use crate::auth::Access;
use crate::error::{Error, Result};
use crate::github::{Client, agent};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Public. The app's private key and client secret must never be here.
const CLIENT_ID: &str = "Iv23liN6GTz1KiWLHYEC";
const TOKEN_URL: &str = "https://github.com/login/oauth/access_token";
/// Where a user picks the repositories this sign-in may reach.
pub const INSTALL_URL: &str = "https://github.com/apps/gh-krit/installations/new";
/// Where a user takes back what they granted; only GitHub can end it completely.
pub const REVOKE_URL: &str = "https://github.com/settings/apps/authorizations";

/// Keeps one secret text. It must be somewhere the system protects, never a plain file.
pub trait TokenStore: Send + Sync {
    fn load(&self) -> Result<Option<String>>;
    fn save(&self, secret: &str) -> Result<()>;
    fn clear(&self) -> Result<()>;
}

/// The system's own keyring. Phones have none here, so their apps bring a `TokenStore`.
pub struct SystemStore;

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
mod system {
    use super::*;
    #[cfg(target_os = "macos")]
    use apple_native_keyring_store::keychain::Store;
    use keyring_core::{CredentialStore, Entry, Error as KeyringError};
    #[cfg(windows)]
    use windows_native_keyring_store::Store;
    #[cfg(target_os = "linux")]
    use zbus_secret_service_keyring_store::Store;

    fn failed(e: KeyringError) -> Error {
        Error::Auth(format!("the system keyring didn't answer as expected: {e}"))
    }

    fn entry() -> Result<Entry> {
        let store: Arc<CredentialStore> = Store::new().map_err(failed)?;
        Entry::new_in_store(&store, "gh-krit", "github.com").map_err(failed)
    }

    impl TokenStore for SystemStore {
        fn load(&self) -> Result<Option<String>> {
            match entry()?.get_password() {
                Ok(s) => Ok(Some(s)),
                Err(KeyringError::NoEntry) => Ok(None),
                Err(e) => Err(failed(e)),
            }
        }

        fn save(&self, secret: &str) -> Result<()> {
            entry()?.set_password(secret).map_err(failed)
        }

        fn clear(&self) -> Result<()> {
            match entry()?.delete_credential() {
                Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
                Err(e) => Err(failed(e)),
            }
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
impl TokenStore for SystemStore {
    fn load(&self) -> Result<Option<String>> {
        Ok(None)
    }

    fn save(&self, _: &str) -> Result<()> {
        Err(Error::Auth("this system has no keyring gh-krit can use".into()))
    }

    fn clear(&self) -> Result<()> {
        Ok(())
    }
}

/// What the store keeps. No `Debug`, so it can't end up in a log.
#[derive(Serialize, Deserialize)]
struct Session {
    login: String,
    #[serde(flatten)]
    tokens: Tokens,
}

#[derive(Serialize, Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: Option<String>,
    /// Unix seconds.
    expires_at: Option<u64>,
}

/// GitHub answers 200 with an `error` name when there is no token.
enum Answer {
    Tokens(Tokens),
    Pending,
    /// Ask this many seconds apart from now on.
    SlowDown(u64),
}

fn understand(v: &Value, now: u64) -> Result<Answer> {
    if let Some(t) = v["access_token"].as_str() {
        return Ok(Answer::Tokens(Tokens {
            access_token: t.into(),
            refresh_token: v["refresh_token"].as_str().map(Into::into),
            expires_at: v["expires_in"].as_u64().map(|s| now + s),
        }));
    }
    Err(Error::Auth(match v["error"].as_str().unwrap_or_default() {
        "authorization_pending" => return Ok(Answer::Pending),
        "slow_down" => return Ok(Answer::SlowDown(v["interval"].as_u64().unwrap_or(10))),
        "expired_token" => "the code expired before it was used; start again".into(),
        "access_denied" => "the sign-in was cancelled on GitHub".into(),
        "bad_refresh_token" => "your browser sign-in has expired; sign in again".into(),
        name => format!("GitHub refused the sign-in: {}", v["error_description"].as_str().unwrap_or(name)),
    }))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn post(url: &str, form: &[(&str, &str)]) -> Result<Value> {
    let mut res = agent()
        .post(url)
        .header("accept", "application/json")
        .header("user-agent", "gh-krit")
        .send_form(form.iter().copied())
        .map_err(|e| Error::Network(e.to_string()))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string().map_err(|e| Error::Network(e.to_string()))?;
    serde_json::from_str(&text).map_err(|_| Error::GitHub { status, message: "sign-in isn't answering properly".into() })
}

fn load(store: &dyn TokenStore) -> Result<Option<Session>> {
    // An entry we can't read is as good as none: signing in again replaces it.
    Ok(store.load()?.and_then(|s| serde_json::from_str(&s).ok()))
}

fn save(store: &dyn TokenStore, s: &Session) -> Result<()> {
    store.save(&serde_json::to_string(s)?)
}

/// Whose sign-in the store holds.
pub(crate) fn saved_login(store: &dyn TokenStore) -> Result<Option<String>> {
    Ok(load(store)?.map(|s| s.login))
}

/// A token for `login` that still works, renewed if it's about to expire.
pub(crate) fn token(store: &dyn TokenStore, login: &str) -> Result<String> {
    let s = fresh(store, now(), |refresh| {
        post(TOKEN_URL, &[("client_id", CLIENT_ID), ("grant_type", "refresh_token"), ("refresh_token", refresh)])
    })?;
    if s.login != login {
        return Err(Error::Auth(format!("the browser sign-in is now for {}, not {login}; open the repository again", s.login)));
    }
    Ok(s.tokens.access_token)
}

fn fresh(store: &dyn TokenStore, now: u64, renew: impl Fn(&str) -> Result<Value>) -> Result<Session> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());

    let old = load(store)?.ok_or_else(|| Error::Auth("you signed out; sign in again".into()))?;
    if old.tokens.expires_at.is_none_or(|t| t > now + 300) {
        return Ok(old);
    }
    let answer = match &old.tokens.refresh_token {
        Some(r) => understand(&renew(r)?, now),
        None => Err(Error::Auth("your browser sign-in has expired; sign in again".into())),
    };
    match answer {
        Ok(Answer::Tokens(tokens)) => {
            let new = Session { login: old.login, tokens };
            save(store, &new)?;
            Ok(new)
        }
        Ok(_) => Err(Error::Auth("GitHub didn't renew the sign-in; try again".into())),
        // A refresh token works once. The app, the CLI and the MCP server share it, so another of
        // them may just have used it.
        Err(e) => {
            std::thread::sleep(Duration::from_millis(500));
            match load(store)? {
                Some(s) if s.tokens.access_token != old.tokens.access_token => Ok(s),
                _ => Err(e),
            }
        }
    }
}

/// Forgets the sign-in on this device. `REVOKE_URL` ends it on GitHub too.
pub fn sign_out(store: &dyn TokenStore) -> Result<()> {
    store.clear()
}

/// A sign-in under way: show `code`, send the user to `url`, then `wait`.
pub struct SignIn {
    pub code: String,
    pub url: String,
    device_code: String,
    interval: u64,
    deadline: Instant,
    cancelled: AtomicBool,
}

impl SignIn {
    /// Asks GitHub for a code. Blocking.
    pub fn start() -> Result<SignIn> {
        let v = post("https://github.com/login/device/code", &[("client_id", CLIENT_ID)])?;
        let (Some(code), Some(url), Some(device_code)) = (v["user_code"].as_str(), v["verification_uri"].as_str(), v["device_code"].as_str()) else {
            understand(&v, 0)?;
            return Err(Error::Auth("GitHub didn't send a sign-in code".into()));
        };
        Ok(SignIn {
            code: code.into(),
            url: url.into(),
            device_code: device_code.into(),
            interval: v["interval"].as_u64().unwrap_or(5),
            deadline: Instant::now() + Duration::from_secs(v["expires_in"].as_u64().unwrap_or(900)),
            cancelled: AtomicBool::new(false),
        })
    }

    /// Makes `wait` stop, from another thread.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    /// Blocks until the user has entered the code, then keeps the sign-in in `store`.
    /// It replaces the one that was there.
    pub fn wait(&self, store: Arc<dyn TokenStore>) -> Result<Access> {
        let mut interval = self.interval;
        let tokens = loop {
            self.pause(interval)?;
            let form = [
                ("client_id", CLIENT_ID),
                ("device_code", self.device_code.as_str()),
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ];
            match post(TOKEN_URL, &form) {
                Ok(v) => match understand(&v, now())? {
                    Answer::Tokens(t) => break t,
                    Answer::Pending => {}
                    Answer::SlowDown(s) => interval = s,
                },
                // A phone can lose its connection while the user is in the browser.
                Err(Error::Network(_)) => {}
                Err(e) => return Err(e),
            }
        };
        let access = Access::from_token(None, tokens.access_token.clone());
        let user = Client::new(&access)?.get("user")?;
        let login = user["login"].as_str().ok_or_else(|| Error::Auth("GitHub didn't say who signed in".into()))?.to_string();
        self.still_wanted()?;
        save(&*store, &Session { login: login.clone(), tokens })?;
        Ok(Access::from_store(login, store))
    }

    fn still_wanted(&self) -> Result<()> {
        if self.cancelled.load(Ordering::Relaxed) { Err(Error::Auth("sign-in cancelled".into())) } else { Ok(()) }
    }

    fn pause(&self, seconds: u64) -> Result<()> {
        let until = Instant::now() + Duration::from_secs(seconds);
        while Instant::now() < until {
            self.still_wanted()?;
            std::thread::sleep(Duration::from_millis(200));
        }
        if Instant::now() > self.deadline {
            return Err(Error::Auth("the code expired before it was used; start again".into()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[derive(Default)]
    struct Fake(Mutex<Option<String>>);

    impl TokenStore for Fake {
        fn load(&self) -> Result<Option<String>> {
            Ok(self.0.lock().unwrap().clone())
        }
        fn save(&self, s: &str) -> Result<()> {
            *self.0.lock().unwrap() = Some(s.into());
            Ok(())
        }
        fn clear(&self) -> Result<()> {
            *self.0.lock().unwrap() = None;
            Ok(())
        }
    }

    fn holding(token: &str, expires_at: u64) -> Fake {
        let f = Fake::default();
        put(&f, token, expires_at);
        f
    }

    fn put(f: &Fake, token: &str, expires_at: u64) {
        let tokens = Tokens { access_token: token.into(), refresh_token: Some(format!("{token}-refresh")), expires_at: Some(expires_at) };
        save(f, &Session { login: "ada".into(), tokens }).unwrap();
    }

    #[test]
    fn renews_only_when_needed_and_keeps_the_new_tokens() {
        let f = holding("old", 10_000);
        assert_eq!(fresh(&f, 1_000, |_| panic!("not yet")).unwrap().tokens.access_token, "old");

        let renew = |r: &str| {
            assert_eq!(r, "old-refresh");
            Ok(json!({"access_token": "new", "refresh_token": "new-refresh", "expires_in": 28800}))
        };
        assert_eq!(fresh(&f, 9_900, renew).unwrap().tokens.access_token, "new");
        let kept = load(&f).unwrap().unwrap();
        assert_eq!((kept.login.as_str(), kept.tokens.refresh_token.as_deref(), kept.tokens.expires_at), ("ada", Some("new-refresh"), Some(38_700)));
    }

    #[test]
    fn uses_what_another_program_renewed() {
        let f = holding("old", 0);
        let s = fresh(&f, 1_000, |_| {
            put(&f, "theirs", 50_000);
            Ok(json!({"error": "bad_refresh_token"}))
        });
        assert_eq!(s.unwrap().tokens.access_token, "theirs");
    }

    #[test]
    fn says_when_to_sign_in_again() {
        let f = holding("old", 0);
        let e = fresh(&f, 1_000, |_| Ok(json!({"error": "bad_refresh_token"}))).err().unwrap();
        assert!(e.to_string().contains("sign in again"));
        // A lost connection must not look like a lost sign-in.
        assert!(matches!(fresh(&f, 1_000, |_| Err(Error::Network("offline".into()))), Err(Error::Network(_))));
        sign_out(&f).unwrap();
        assert!(matches!(token(&f, "ada"), Err(Error::Auth(_))));
    }

    #[test]
    fn a_token_is_only_for_the_account_that_asked() {
        let f = holding("t", u64::MAX);
        assert_eq!(token(&f, "ada").unwrap(), "t");
        assert!(token(&f, "bob").is_err());
    }

    #[test]
    fn understands_the_device_flow() {
        assert!(matches!(understand(&json!({"error": "authorization_pending"}), 0), Ok(Answer::Pending)));
        assert!(matches!(understand(&json!({"error": "slow_down", "interval": 12}), 0), Ok(Answer::SlowDown(12))));
        assert!(understand(&json!({"error": "access_denied"}), 0).is_err());
        assert!(understand(&json!({}), 0).is_err());
    }
}
