use axum::http::HeaderMap;
use sha1::{Digest, Sha1};
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Default)]
pub struct RegGuardState {
    pub ip_reg_times: HashMap<String, Vec<u64>>,
    pub ip_tried_users: HashMap<String, HashSet<String>>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn verify_geo_and_network(ip_str: &str, headers: &HeaderMap) -> Result<(), &'static str> {
    if headers.contains_key("x-forwarded-for")
        || headers.contains_key("via")
        || headers.contains_key("forwarded")
    {
        return Err("Registration through external HTTP proxies is blocked by shop security policy.");
    }

    if let Some(cf_country) = headers.get("cf-ipcountry").and_then(|v| v.to_str().ok()) {
        if !cf_country.eq_ignore_ascii_case("US") {
            return Err("Registration is restricted to authorized US shop locations.");
        }
    }

    let ip: IpAddr = ip_str
        .parse()
        .map_err(|_| "Unrecognized client network address.")?;

    let allowed = match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_loopback(),
    };

    if !allowed {
        return Err("Geo-Protection: Registration is restricted to the local shop network.");
    }
    Ok(())
}

pub fn screen_bot_and_stuffing(
    guard_mtx: &Mutex<RegGuardState>,
    ip: &str,
    username: &str,
    headers: &HeaderMap,
    captcha_created_ms: Option<u64>,
) -> Result<(), &'static str> {
    let ua = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let ua_low = ua.to_ascii_lowercase();
    if ua.len() < 8
        || ["curl/", "python-requests", "scrapy", "bot", "spider", "headless", "selenium", "puppeteer"]
            .iter()
            .any(|sig| ua_low.contains(sig))
    {
        return Err("Automated client blocked by bot protection.");
    }

    let now = now_ms();
    if let Some(issued) = captcha_created_ms {
        if now.saturating_sub(issued) < 1_200 {
            return Err("Submission too fast — please complete verification manually.");
        }
    }

    let mut guard = guard_mtx.lock().unwrap();
    let times = guard.ip_reg_times.entry(ip.to_string()).or_default();
    times.retain(|&t| now.saturating_sub(t) < 3_600_000);
    if times.len() >= 3 {
        return Err("Registration rate limit reached for this device (max 3 per hour).");
    }
    times.push(now);

    let tried = guard.ip_tried_users.entry(ip.to_string()).or_default();
    tried.insert(username.to_ascii_lowercase());
    if tried.len() > 6 {
        return Err("Credential-stuffing pattern detected and blocked.");
    }

    Ok(())
}

pub fn validate_credential_hygiene(username: &str, password: &str, pin: &str) -> Result<(), &'static str> {
    if username.len() < 3 || username.len() > 24 {
        return Err("Username must be 3 to 24 characters.");
    }
    if !username.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err("Username may only contain letters, numbers, and underscores.");
    }
    if password.len() < 12 || password.len() > 128 {
        return Err("Passphrase must be between 12 and 128 characters.");
    }
    if password.eq_ignore_ascii_case(username)
        || password.to_ascii_lowercase().contains(&username.to_ascii_lowercase())
    {
        return Err("Passphrase cannot contain your username.");
    }
    let unique_chars: HashSet<char> = password.chars().collect();
    if unique_chars.len() < 6 {
        return Err("Passphrase lacks character variety (use at least 6 distinct characters).");
    }
    if !pin.is_empty() {
        if pin.len() != 5 || !pin.chars().all(|c| c.is_ascii_digit()) {
            return Err("Quick PIN must be exactly 5 digits.");
        }
        if ["00000", "11111", "12345", "54321", "99999"].contains(&pin) {
            return Err("Choose a non-sequential 5-digit PIN.");
        }
    }
    Ok(())
}

pub async fn check_hibp_pwned(password: &str) -> Result<u64, String> {
    let mut hasher = Sha1::new();
    hasher.update(password.as_bytes());
    let digest = format!("{:X}", hasher.finalize());
    let prefix = digest[..5].to_string();
    let suffix = digest[5..].to_string();

    tokio::task::spawn_blocking(move || {
        let host = ["api", "pwnedpasswords", "com"].join(".");
        let url = format!("https://{}/range/{}", host, prefix);

        let resp = ureq::get(&url)
            .set("Add-Padding", "true")
            .set("User-Agent", "ThermoTS-Security-Gate")
            .timeout(Duration::from_secs(6))
            .call()
            .map_err(|e| format!("Could not reach Have I Been Pwned API: {}", e))?;

        let body = resp
            .into_string()
            .map_err(|e| format!("Invalid HIBP response: {}", e))?;

        for line in body.lines() {
            if let Some((hash_suf, count_str)) = line.split_once(':') {
                if hash_suf.trim().eq_ignore_ascii_case(&suffix) {
                    return Ok(count_str.trim().parse::<u64>().unwrap_or(1));
                }
            }
        }
        Ok(0)
    })
    .await
    .map_err(|_| "HIBP worker task failed.".to_string())?
}
