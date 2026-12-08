use crate::db::{save_store, ThermoStore, UserAccount};
use chrono::Local;
use pbkdf2::pbkdf2_hmac;
use rand::Rng;
use serde::Serialize;
use sha2::Sha256;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use subtle::ConstantTimeEq;

pub fn now_ms() -> u64 {
  SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .unwrap_or_default()
    .as_millis() as u64
}

fn random_hex(byte_len: usize) -> String {
  let mut rng = rand::thread_rng();
  (0..byte_len)
    .map(|_| format!("{:02x}", rng.gen::<u8>()))
    .collect()
}

fn hex_to_bytes(hex: &str) -> Vec<u8> {
  (0..hex.len())
    .step_by(2)
    .filter_map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok())
    .collect()
}

fn hash_secret(secret: &str, salt_hex: &str) -> String {
  let mut salt = hex_to_bytes(salt_hex);
  let mut out = [0u8; 32];
  pbkdf2_hmac::<Sha256>(secret.as_bytes(), &salt, 100_000, &mut out);
  let hex = out.iter().map(|b| format!("{:02x}", b)).collect();
  crate::security::memory::scrub_secret_bytes(&mut out);
  crate::security::memory::scrub_secret_bytes(&mut salt);
  hex
}

fn ct_eq_hex(a: &str, b: &str) -> bool {
  a.len() == b.len() && bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct SessionRecord {
  pub token: String,
  pub username: String,
  pub ip: String,
  pub device: String,
  pub last_seen_ms: u64,
  pub expires_ms: u64,
}

#[derive(Clone)]
pub struct CaptchaRecord {
  pub answer: i32,
  pub created_ms: u64,
}

#[derive(Clone, Default)]
pub struct FailRecord {
  pub count: u32,
  pub locked_until_ms: u64,
}

pub struct AuthState {
  pub sessions: HashMap<String, SessionRecord>,
  pub captchas: HashMap<String, CaptchaRecord>,
  pub failures: HashMap<String, FailRecord>,
}

const SESS_FILE: &str = "thermo_rs_sessions.json";

pub fn load_sessions() -> HashMap<String, SessionRecord> {
  let now = now_ms();
  let mut map: HashMap<String, SessionRecord> =
    std::fs::read_to_string(SESS_FILE)
      .ok()
      .and_then(|s| serde_json::from_str(&s).ok())
      .unwrap_or_default();
  map.retain(|_, s| now <= s.expires_ms);
  map
}

pub fn save_sessions(guard: &AuthState) {
  if let Ok(json) = serde_json::to_string(&guard.sessions) {
    let tmp = format!("{}.tmp", SESS_FILE);
    if std::fs::write(&tmp, json).is_ok() {
      let _ = std::fs::rename(&tmp, SESS_FILE);
    }
  }
}

impl Default for AuthState {
  fn default() -> Self {
    Self {
      sessions: load_sessions(),
      captchas: HashMap::new(),
      failures: HashMap::new(),
    }
  }
}

fn check_rate_limit(guard: &AuthState, key: &str) -> Result<(), String> {
  let now = now_ms();
  if let Some(rec) = guard.failures.get(key) {
    if now < rec.locked_until_ms {
      let secs = (rec.locked_until_ms - now).div_ceil(1000);
      return Err(format!("Too many failed attempts. Try again in {}s.", secs));
    }
  }
  Ok(())
}

fn record_failure(guard: &mut AuthState, key: &str) {
  let now = now_ms();
  let rec = guard.failures.entry(key.to_string()).or_default();
  rec.count += 1;
  if rec.count >= 10 {
    rec.locked_until_ms = now + 300_000;
  } else if rec.count >= 5 {
    rec.locked_until_ms = now + 60_000;
  }
}

fn clear_failures(guard: &mut AuthState, key: &str) {
  guard.failures.remove(key);
}

#[derive(Serialize)]
pub struct SessionView {
  pub id: String,
  pub username: String,
  pub ip: String,
  pub device: String,
  #[serde(rename = "minsAgo")]
  pub mins_ago: u64,
  pub current: bool,
}

pub fn generate_captcha(auth: &Mutex<AuthState>) -> (String, String) {
  let mut rng = rand::thread_rng();
  let a = rng.gen_range(2..16);
  let b = rng.gen_range(2..16);
  let id = random_hex(8);
  let mut guard = auth.lock().unwrap();
  guard.captchas.insert(
    id.clone(),
    CaptchaRecord {
      answer: a + b,
      created_ms: now_ms(),
    },
  );
  (id, format!("What is {} + {}?", a, b))
}

fn consume_captcha(
  guard: &mut AuthState,
  cid: &str,
  ans_str: &str,
) -> Result<(), &'static str> {
  let rec = guard
    .captchas
    .remove(cid)
    .ok_or("Verification challenge expired. Click refresh and try again.")?;
  if now_ms().saturating_sub(rec.created_ms) > 300_000 {
    return Err("Verification challenge expired. Click refresh and try again.");
  }
  let clean_ans = ans_str.trim();
  if clean_ans.is_empty()
    || clean_ans.len() > 3
    || !clean_ans.chars().all(|c| c.is_ascii_digit())
  {
    return Err("CAPTCHA answer must be digits only.");
  }
  let ans: i32 = clean_ans
    .parse()
    .map_err(|_| "Incorrect verification answer.")?;
  if ans != rec.answer {
    return Err("Incorrect verification answer.");
  }
  Ok(())
}

fn create_session(
  guard: &mut AuthState,
  username: &str,
  ip: &str,
  ua: &str,
) -> String {
  let token = random_hex(32);
  let device = if ua.contains("Android") {
    "Android App"
  } else if ua.contains("Java") {
    "Desktop Swing"
  } else {
    "Web Browser"
  };
  let now = now_ms();
  guard.sessions.insert(
    token.clone(),
    SessionRecord {
      token: token.clone(),
      username: username.to_string(),
      ip: ip.to_string(),
      device: device.to_string(),
      last_seen_ms: now,
      expires_ms: now + 12 * 3600 * 1000,
    },
  );
  save_sessions(guard);
  token
}

pub fn register_user(
  store_mtx: &Mutex<ThermoStore>,
  auth_mtx: &Mutex<AuthState>,
  ip: &str,
  ua: &str,
  form: &HashMap<String, String>,
) -> Result<(String, String), String> {
  let user = form.get("username").map(|s| s.trim()).unwrap_or("");
  let pass = form.get("password").map(|s| s.as_str()).unwrap_or("");
  let conf = form
    .get("confirmPassword")
    .map(|s| s.as_str())
    .unwrap_or("");
  let pin = form.get("pin").map(|s| s.trim()).unwrap_or("");
  let cid = form.get("captchaId").map(|s| s.as_str()).unwrap_or("");
  let cans = form.get("captchaAns").map(|s| s.as_str()).unwrap_or("");

  {
    let mut auth = auth_mtx.lock().unwrap();
    consume_captcha(&mut auth, cid, cans)?;
  }

  if user.len() < 3
    || user.len() > 24
    || !user.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
  {
    return Err(
      "Username must be 3-24 letters, numbers, or underscores.".into(),
    );
  }
  if pass.len() < 12 {
    return Err("Passphrase must be at least 12 characters.".into());
  }
  if pass != conf {
    return Err("Passphrases do not match.".into());
  }
  if !pin.is_empty()
    && (pin.len() != 5 || !pin.chars().all(|c| c.is_ascii_digit()))
  {
    return Err("Quick PIN must be exactly 5 digits (or leave blank).".into());
  }

  let mut store = store_mtx.lock().unwrap();
  if store
    .users
    .iter()
    .any(|u| u.username.eq_ignore_ascii_case(user))
  {
    return Err("That operator username is already registered.".into());
  }

  let salt_hex = random_hex(16);
  let pass_hash_hex = hash_secret(pass, &salt_hex);
  let pin_hash_hex = if pin.is_empty() {
    None
  } else {
    Some(hash_secret(pin, &salt_hex))
  };
  let rec_code = format!("TH-{}", random_hex(6).to_uppercase());
  let recovery_code_hash = hash_secret(&rec_code, &salt_hex);

  let id = store.next_id;
  store.next_id += 1;
  let is_first_user = store.users.is_empty();

  store.users.push(UserAccount {
    id,
    username: user.to_string(),
    salt_hex,
    pass_hash_hex,
    pin_hash_hex,
    recovery_code_hash,
    created_at: Local::now().format("%Y-%m-%d").to_string(),
    role: if is_first_user {
      crate::db::UserRole::Admin
    } else {
      crate::db::UserRole::Operator
    },
  });
  save_store(&mut store);
  drop(store);

  let mut auth = auth_mtx.lock().unwrap();
  let tok = create_session(&mut auth, user, ip, ua);
  Ok((tok, user.to_string()))
}

pub fn login_user(
  store_mtx: &Mutex<ThermoStore>,
  auth_mtx: &Mutex<AuthState>,
  ip: &str,
  ua: &str,
  form: &HashMap<String, String>,
) -> Result<(String, String), String> {
  let user = form.get("username").map(|s| s.trim()).unwrap_or("");
  let mode = form.get("mode").map(|s| s.as_str()).unwrap_or("");
  let secret = form
    .get("credential")
    .or_else(|| form.get("secret"))
    .or_else(|| form.get("password"))
    .or_else(|| form.get("pin"))
    .or_else(|| form.get("recoveryCode"))
    .map(|s| s.as_str())
    .unwrap_or("");
  let cid = form.get("captchaId").map(|s| s.as_str()).unwrap_or("");
  let cans = form.get("captchaAns").map(|s| s.as_str()).unwrap_or("");
  {
    let mut auth = auth_mtx.lock().unwrap();
    check_rate_limit(&auth, ip)?;
    if let Err(e) = consume_captcha(&mut auth, cid, cans) {
      record_failure(&mut auth, ip);
      return Err(e.into());
    }
  }

  let store = store_mtx.lock().unwrap();
  let Some(acct) = store
    .users
    .iter()
    .find(|u| u.username.eq_ignore_ascii_case(user))
  else {
    drop(store);
    let mut auth = auth_mtx.lock().unwrap();
    record_failure(&mut auth, ip);
    return Err("Invalid credentials.".into());
  };

  let cand_hash = hash_secret(secret, &acct.salt_hex);
  let ok = match mode {
    "pin" => acct
      .pin_hash_hex
      .as_deref()
      .map(|ph| ct_eq_hex(ph, &cand_hash))
      .unwrap_or(false),
    "recovery" => ct_eq_hex(&acct.recovery_code_hash, &cand_hash),
    _ => {
      ct_eq_hex(&acct.pass_hash_hex, &cand_hash)
        || acct
          .pin_hash_hex
          .as_deref()
          .map(|ph| ct_eq_hex(ph, &cand_hash))
          .unwrap_or(false)
        || ct_eq_hex(&acct.recovery_code_hash, &cand_hash)
    }
  };

  let canonical_user = acct.username.clone();
  drop(store);

  if !ok {
    let mut auth = auth_mtx.lock().unwrap();
    record_failure(&mut auth, ip);
    return Err("Invalid credentials.".into());
  }

  let mut auth = auth_mtx.lock().unwrap();
  clear_failures(&mut auth, ip);
  let tok = create_session(&mut auth, &canonical_user, ip, ua);
  Ok((tok, canonical_user))
}

pub fn validate_session(
  auth_mtx: &Mutex<AuthState>,
  token: &str,
) -> Option<String> {
  if token.is_empty() {
    return None;
  }
  let now = now_ms();
  let mut auth = auth_mtx.lock().unwrap();
  if let Some(sess) = auth.sessions.get_mut(token) {
    if now > sess.expires_ms {
      auth.sessions.remove(token);
      return None;
    }
    sess.last_seen_ms = now;
    return Some(sess.username.clone());
  }
  None
}

pub fn list_sessions(
  auth_mtx: &Mutex<AuthState>,
  current_token: &str,
) -> Vec<SessionView> {
  let now = now_ms();
  let auth = auth_mtx.lock().unwrap();
  auth
    .sessions
    .values()
    .filter(|s| now <= s.expires_ms)
    .map(|s| SessionView {
      id: s.token.chars().take(16).collect(),
      username: s.username.clone(),
      ip: s.ip.clone(),
      device: s.device.clone(),
      mins_ago: now.saturating_sub(s.last_seen_ms) / 60_000,
      current: s.token == current_token,
    })
    .collect()
}

pub fn revoke_sessions(
  auth_mtx: &Mutex<AuthState>,
  current_token: &str,
  prefix: &str,
  all_others: bool,
) {
  let mut auth = auth_mtx.lock().unwrap();
  auth.sessions.retain(|tok, _| {
    if tok == current_token {
      return true;
    }
    if all_others {
      return false;
    }
    !(!prefix.is_empty() && tok.starts_with(prefix))
  });
  save_sessions(&auth);
}
