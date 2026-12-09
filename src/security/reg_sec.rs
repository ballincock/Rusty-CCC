use axum::http::HeaderMap;
use sha1::{Digest, Sha1};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use zeroize::Zeroize;

const WINDOW_MS: u64 = 3_600_000;
const MIN_HUMAN_SOLVE_MS: u64 = 1_200;
const MAX_REGS_PER_HOUR: usize = 3;
const MAX_DISTINCT_USERS_PER_HOUR: usize = 6;
const MAX_TRACKED_IPS: usize = 1_024;

#[derive(Default)]
pub struct RegGuardState {
  pub ip_reg_times: HashMap<String, Vec<u64>>,
  pub ip_tried_users: HashMap<String, HashMap<String, u64>>,
}

fn now_ms() -> u64 {
  SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .unwrap_or_default()
    .as_millis() as u64
}

fn is_local_network_ip(ip: IpAddr) -> bool {
  match ip {
    IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
    IpAddr::V6(v6) => {
      if let Some(v4) = v6.to_ipv4_mapped() {
        return v4.is_loopback() || v4.is_private() || v4.is_link_local();
      }
      v6.is_loopback() || v6.is_unique_local() || v6.is_unicast_link_local()
    }
  }
}

pub fn verify_geo_and_network(
  ip_str: &str,
  headers: &HeaderMap,
) -> Result<(), &'static str> {
  for proxy_hdr in [
    "x-forwarded-for",
    "x-real-ip",
    "true-client-ip",
    "via",
    "forwarded",
  ] {
    if headers.contains_key(proxy_hdr) {
      return Err(
        "Registration through external HTTP proxies is blocked by shop security policy.",
      );
    }
  }

  if let Some(cf_country) =
    headers.get("cf-ipcountry").and_then(|v| v.to_str().ok())
  {
    if !cf_country.trim().eq_ignore_ascii_case("US") {
      return Err(
        "Registration is restricted to authorized US shop locations.",
      );
    }
  }

  let clean_ip = ip_str.trim().trim_start_matches('[').trim_end_matches(']');
  let ip: IpAddr = clean_ip
    .parse()
    .map_err(|_| "Unrecognized client network address.")?;

  if !is_local_network_ip(ip) {
    return Err(
      "Geo-Protection: Registration is restricted to the local shop network.",
    );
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
    || [
      "curl/",
      "wget/",
      "python-requests",
      "httpx",
      "go-http-client",
      "scrapy",
      "bot",
      "spider",
      "headless",
      "selenium",
      "puppeteer",
      "playwright",
      "phantomjs",
    ]
    .iter()
    .any(|sig| ua_low.contains(sig))
  {
    return Err("Automated client blocked by bot protection.");
  }

  let now = now_ms();
  let Some(issued) = captcha_created_ms else {
    return Err("Missing or expired verification challenge.");
  };
  if now.saturating_sub(issued) < MIN_HUMAN_SOLVE_MS {
    return Err("Submission too fast — please complete verification manually.");
  }

  let mut guard = guard_mtx.lock().unwrap();

  if guard.ip_reg_times.len() >= MAX_TRACKED_IPS {
    guard.ip_reg_times.retain(|_, v| {
      v.retain(|&t| now.saturating_sub(t) < WINDOW_MS);
      !v.is_empty()
    });
    guard.ip_tried_users.retain(|_, users| {
      users.retain(|_, &mut t| now.saturating_sub(t) < WINDOW_MS);
      !users.is_empty()
    });
  }

  let tried = guard.ip_tried_users.entry(ip.to_string()).or_default();
  tried.retain(|_, &mut t| now.saturating_sub(t) < WINDOW_MS);
  let clean_user: String = username
    .trim()
    .chars()
    .take(32)
    .collect::<String>()
    .to_ascii_lowercase();
  if !clean_user.is_empty() {
    tried.insert(clean_user, now);
  }
  if tried.len() > MAX_DISTINCT_USERS_PER_HOUR {
    return Err("Credential-stuffing pattern detected and blocked.");
  }

  let times = guard.ip_reg_times.entry(ip.to_string()).or_default();
  times.retain(|&t| now.saturating_sub(t) < WINDOW_MS);
  if times.len() >= MAX_REGS_PER_HOUR {
    return Err(
      "Registration rate limit reached for this device (max 3 per hour).",
    );
  }
  times.push(now);

  Ok(())
}

pub fn validate_credential_hygiene(
  username: &str,
  password: &str,
  pin: &str,
) -> Result<(), &'static str> {
  if username.len() < 3 || username.len() > 24 {
    return Err("Username must be 3 to 24 characters.");
  }
  if !username
    .chars()
    .all(|c| c.is_ascii_alphanumeric() || c == '_')
  {
    return Err("Username may only contain letters, numbers, and underscores.");
  }
  if password.len() < 12 || password.len() > 128 {
    return Err("Passphrase must be between 12 and 128 characters.");
  }
  if password.chars().any(|c| c.is_control()) {
    return Err("Passphrase cannot contain control characters.");
  }

  let pass_low = password.to_ascii_lowercase();
  let user_low = username.to_ascii_lowercase();
  let user_rev: String = user_low.chars().rev().collect();
  if pass_low.contains(&user_low) || pass_low.contains(&user_rev) {
    return Err(
      "Passphrase cannot contain your username (forward or reversed).",
    );
  }
  if ["thermofoil", "thermo_rs", "thermots", "password123"]
    .iter()
    .any(|banned| pass_low.contains(banned))
  {
    return Err("Passphrase is too predictable for workshop security policy.");
  }

  let unique_chars: HashSet<char> = password.chars().collect();
  if unique_chars.len() < 6 {
    return Err("Passphrase lacks character variety (use at least 6 distinct characters).");
  }

  if !pin.is_empty() {
    if pin.len() != 5 || !pin.chars().all(|c| c.is_ascii_digit()) {
      return Err("Quick PIN must be exactly 5 digits.");
    }
    let bytes = pin.as_bytes();
    let all_same = bytes.windows(2).all(|w| w[0] == w[1]);
    let seq_up = bytes.windows(2).all(|w| w[1] == w[0] + 1);
    let seq_down = bytes.windows(2).all(|w| w[0] == w[1] + 1);
    if all_same || seq_up || seq_down {
      return Err("Choose a non-repeated, non-sequential 5-digit PIN.");
    }
  }
  Ok(())
}

pub async fn check_hibp_pwned(password: &str) -> Result<u64, String> {
  let mut hasher = Sha1::new();
  hasher.update(password.as_bytes());
  let mut digest = format!("{:X}", hasher.finalize());
  let mut prefix = digest[..5].to_string();
  let mut suffix = digest[5..].to_string();
  digest.zeroize();

  let res = tokio::task::spawn_blocking(move || {
    let host = ["api", "pwnedpasswords", "com"].join(".");
    let url = format!("https://{}/range/{}", host, prefix);
    prefix.zeroize();

    let resp = ureq::get(&url)
      .set("Add-Padding", "true")
      .set("User-Agent", "ThermoTS-Security-Gate")
      .timeout(Duration::from_secs(6))
      .call()
      .map_err(|e| {
        suffix.zeroize();
        format!("Could not reach Have I Been Pwned API: {}", e)
      })?;

    let mut body = String::new();
    resp
      .into_reader()
      .take(256 * 1024)
      .read_to_string(&mut body)
      .map_err(|e| {
        suffix.zeroize();
        format!("Invalid HIBP response: {}", e)
      })?;

    let mut found_count = 0u64;
    for line in body.lines() {
      if let Some((hash_suf, count_str)) = line.split_once(':') {
        if hash_suf.trim().eq_ignore_ascii_case(&suffix) {
          let count = count_str.trim().parse::<u64>().unwrap_or(0);
          if count > 0 {
            found_count = count;
            break;
          }
        }
      }
    }
    suffix.zeroize();
    Ok(found_count)
  })
  .await
  .map_err(|_| "HIBP worker task failed.".to_string())?;

  res
}
