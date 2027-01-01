//! Limits how often something can be tried. Counts are kept in memory: they
//! reset on restart and are per server, so move them to Redis before running
//! more than one.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::{AppError, AppResult};

const MINUTE: Duration = Duration::from_secs(60);
const LOGIN_WINDOW: Duration = Duration::from_secs(15 * 60);
const HOUR: Duration = Duration::from_secs(60 * 60);

/// Wrong passwords for one account from one address.
const LOGIN_PER_ACCOUNT_AND_IP: u32 = 5;
/// Wrong passwords for one account from everywhere. Higher, because reaching
/// it also keeps the real owner out.
const LOGIN_PER_ACCOUNT: u32 = 50;
/// The per-address limits are generous: mobile networks put many people
/// behind one address.
const LOGIN_PER_IP: u32 = 100;
const SIGNUP_PER_IP: u32 = 30;
const RESET_PER_IP: u32 = 30;
const RESET_PER_EMAIL: u32 = 5;
const SUPPORT_PER_USER: u32 = 5;

/// Hashed, so a long email cannot use up memory.
type Key = [u8; 32];

#[derive(Clone, Default)]
pub struct RateLimiter(Arc<Mutex<Counters>>);

#[derive(Default)]
struct Counters {
    entries: HashMap<Key, Entry>,
    prune_at: usize,
}

struct Entry {
    count: u32,
    ends_at: Instant,
}

/// A login being checked. It counts as failed until `succeeded` is called, so
/// many guesses sent at once cannot slip through together.
pub struct LoginAttempt {
    limiter: RateLimiter,
    account_and_ip: Key,
    account: Key,
    ip: Key,
}

impl LoginAttempt {
    pub fn succeeded(self) {
        let mut counters = self.limiter.lock();
        counters.entries.remove(&self.account_and_ip);
        for key in [self.account, self.ip] {
            if let Some(entry) = counters.entries.get_mut(&key) {
                entry.count = entry.count.saturating_sub(1);
            }
        }
    }
}

impl RateLimiter {
    pub fn login(&self, email: &str, ip: IpAddr) -> AppResult<LoginAttempt> {
        let ip = network(ip);
        let attempt = LoginAttempt {
            limiter: self.clone(),
            account_and_ip: key(&["login", email, &ip]),
            account: key(&["login-account", email]),
            ip: key(&["login-ip", &ip]),
        };
        let too_many = "Too many login attempts";
        self.hit(attempt.account_and_ip, LOGIN_PER_ACCOUNT_AND_IP, LOGIN_WINDOW, too_many)?;
        self.hit(attempt.ip, LOGIN_PER_IP, LOGIN_WINDOW, too_many)?;
        self.hit(attempt.account, LOGIN_PER_ACCOUNT, LOGIN_WINDOW, too_many)?;
        Ok(attempt)
    }

    pub fn signup(&self, ip: IpAddr) -> AppResult<()> {
        self.hit(key(&["signup", &network(ip)]), SIGNUP_PER_IP, HOUR, "Too many signups")
    }

    pub fn support(&self, user_id: Uuid) -> AppResult<()> {
        let key = key(&["support", &user_id.to_string()]);
        self.hit(key, SUPPORT_PER_USER, HOUR, "You already sent us several messages")
    }

    /// Applied before looking the account up, so that the answer is the same
    /// for emails with and without one.
    pub fn password_reset(&self, email: &str, ip: IpAddr) -> AppResult<()> {
        let too_many = "Too many codes requested";
        self.hit(key(&["reset-ip", &network(ip)]), RESET_PER_IP, HOUR, too_many)?;
        self.hit(key(&["reset-wait", email]), 1, MINUTE, "A code was just requested")?;
        self.hit(key(&["reset", email]), RESET_PER_EMAIL, HOUR, too_many)
    }

    fn hit(&self, key: Key, max: u32, window: Duration, message: &str) -> AppResult<()> {
        self.lock().hit(key, max, window, Instant::now()).map_err(|wait| {
            let seconds = wait.as_secs() + 1;
            let wait = match seconds {
                1 => "1 second".to_string(),
                2..=90 => format!("{seconds} seconds"),
                _ => format!("{} minutes", seconds.div_ceil(60)),
            };
            AppError::rate_limited(format!("{message}. Please try again in {wait}"), seconds)
        })
    }

    fn lock(&self) -> MutexGuard<'_, Counters> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Counters {
    /// `Err` holds how long until the next try is allowed.
    fn hit(&mut self, key: Key, max: u32, window: Duration, now: Instant) -> Result<(), Duration> {
        if self.entries.len() >= self.prune_at {
            self.entries.retain(|_, entry| entry.ends_at > now);
            self.prune_at = (self.entries.len() * 2).max(10_000);
        }
        let entry = self.entries.entry(key).or_insert(Entry { count: 0, ends_at: now + window });
        if entry.ends_at <= now {
            *entry = Entry { count: 0, ends_at: now + window };
        }
        if entry.count >= max {
            return Err(entry.ends_at - now);
        }
        entry.count += 1;
        Ok(())
    }
}

fn key(parts: &[&str]) -> Key {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update(part.as_bytes());
        hash.update([0]);
    }
    hash.finalize().into()
}

/// One IPv6 customer has a whole /64 to pick addresses from, so it counts as
/// one address.
fn network(ip: IpAddr) -> String {
    match ip.to_canonical() {
        IpAddr::V4(ip) => ip.to_string(),
        IpAddr::V6(ip) => {
            let s = ip.segments();
            format!("{:x}:{:x}:{:x}:{:x}", s[0], s[1], s[2], s[3])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn blocks_after_the_limit_until_the_window_ends() {
        let mut counters = Counters::default();
        let (k, now) = (key(&["k"]), Instant::now());
        assert!(counters.hit(k, 2, MINUTE, now).is_ok());
        assert!(counters.hit(k, 2, MINUTE, now).is_ok());
        assert_eq!(counters.hit(k, 2, MINUTE, now), Err(MINUTE));
        assert!(counters.hit(key(&["other"]), 2, MINUTE, now).is_ok());
        assert!(counters.hit(k, 2, MINUTE, now + MINUTE).is_ok());
    }

    #[test]
    fn a_successful_login_clears_the_count() {
        let limiter = RateLimiter::default();
        let home = ip("203.0.113.1");
        for _ in 0..4 {
            limiter.login("a@b.c", home).unwrap();
        }
        limiter.login("a@b.c", home).unwrap().succeeded();
        for _ in 0..5 {
            limiter.login("a@b.c", home).unwrap();
        }
        assert!(limiter.login("a@b.c", home).is_err());
        // The owner can still log in from elsewhere, and others from here.
        assert!(limiter.login("a@b.c", ip("203.0.113.2")).is_ok());
        assert!(limiter.login("d@e.f", home).is_ok());
    }

    #[test]
    fn guesses_from_many_addresses_are_limited() {
        let limiter = RateLimiter::default();
        let blocked = (0..60)
            .filter(|n| limiter.login("a@b.c", ip(&format!("203.0.113.{n}"))).is_err())
            .count();
        assert_eq!(blocked, 10);
    }

    #[test]
    fn groups_addresses_by_network() {
        assert_eq!(network(ip("2001:db8:1:2::1")), network(ip("2001:db8:1:2:ffff::9")));
        assert_ne!(network(ip("2001:db8:1:2::1")), network(ip("2001:db8:1:3::1")));
        assert_eq!(network(ip("::ffff:203.0.113.1")), "203.0.113.1");
    }
}
