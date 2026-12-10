use crate::auth::AuthState;
use crate::db::ThermoStore;
use std::collections::HashMap;
use zeroize::Zeroize;

pub const MAX_JOBS: usize = 500;
pub const MAX_PIECES_PER_JOB: usize = 250;
pub const MAX_NOTES_PER_JOB: usize = 100;
pub const MAX_INVENTORY_ITEMS: usize = 1_000;
pub const MAX_CHAT_HISTORY: usize = 500;
pub const MAX_CHAT_MSG_CHARS: usize = 1_000;
pub const MAX_TABLE_STATE_BYTES: usize = 262_144;
pub const MAX_CSV_EXPORT_BYTES: usize = 524_288;
pub const MAX_ACTIVE_SESSIONS: usize = 128;
pub const MAX_PENDING_CAPTCHAS: usize = 512;
pub const MAX_RATE_LIMIT_KEYS: usize = 2_048;
pub const MAX_FORM_FIELD_LEN: usize = 16_384;
pub const ACTIVE_PIN_WINDOW_MS: u64 = 300_000;

const MAX_RUN_LOGS: usize = 5_000;
const MAX_INCIDENTS: usize = 1_000;
const MAX_ALERTS: usize = 500;

pub fn scrub_secret_string(secret: &mut String) {
  secret.zeroize();
}

pub fn scrub_secret_bytes(buf: &mut [u8]) {
  buf.zeroize();
}

pub fn scrub_auth_form(form: &mut HashMap<String, String>) {
  for val in form.values_mut() {
    val.zeroize();
  }
  form.clear();
  form.shrink_to_fit();
}

pub fn sanitize_dimension(val: f64, min: f64, max: f64) -> f64 {
  if !val.is_finite() {
    return min;
  }
  val.clamp(min, max)
}

pub fn sanitize_qty(val: i64, min: i64, max: i64) -> i64 {
  if min > max {
    return min;
  }
  val.clamp(min, max)
}

pub fn enforce_form_bounds(
  form: &HashMap<String, String>,
) -> Result<(), &'static str> {
  if form.len() > 64 {
    return Err("Too many form parameters.");
  }
  for (k, v) in form {
    if k.is_empty() || k.len() > 64 || v.len() > MAX_FORM_FIELD_LEN {
      return Err("Input field exceeds Thermo.TS buffer safety limit.");
    }
    if k.contains('\0') || v.contains('\0') {
      return Err("Null byte injection rejected.");
    }
  }
  Ok(())
}

pub fn sanitize_csv_cell(raw: &str) -> String {
  let stripped: String = raw
    .chars()
    .filter(|&c| !c.is_control() || c == ' ')
    .take(512)
    .collect();
  let trimmed = stripped.trim_start();
  let safe = if trimmed.starts_with(['=', '+', '-', '@', '\t']) {
    format!("'{}", stripped)
  } else {
    stripped
  };
  format!("\"{}\"", safe.replace('"', "\"\""))
}

pub fn finalize_csv_buffer(mut csv: String) -> Result<String, &'static str> {
  if csv.len() > MAX_CSV_EXPORT_BYTES {
    let mut end = MAX_CSV_EXPORT_BYTES;
    while end > 0 && !csv.is_char_boundary(end) {
      end -= 1;
    }
    csv.truncate(end);
    csv.shrink_to_fit();
    return Err("CSV export exceeded 512 KB memory safety ceiling.");
  }
  csv.shrink_to_fit();
  Ok(csv)
}

pub fn compact_thermo_store(
  store: &mut ThermoStore,
) -> Result<(), &'static str> {
  if store.jobs.len() > MAX_JOBS {
    return Err("Active/completed job archive limit (500) reached.");
  }
  if store.inventory.len() > MAX_INVENTORY_ITEMS {
    return Err("Inventory item limit (1,000) reached.");
  }
  for j in &mut store.jobs {
    j.quote_price = sanitize_dimension(j.quote_price, 0.0, 1_000_000.0);
    if j.pieces.len() > MAX_PIECES_PER_JOB {
      j.pieces.truncate(MAX_PIECES_PER_JOB);
    }
    for p in &mut j.pieces {
      p.width = sanitize_dimension(p.width, 0.5, 240.0);
      p.height = sanitize_dimension(p.height, 0.5, 240.0);
      p.quantity = sanitize_qty(p.quantity, 1, 10_000);
      p.completed_qty = sanitize_qty(p.completed_qty, 0, p.quantity);
      p.color.shrink_to_fit();
      p.part_type.shrink_to_fit();
    }
    if j.notes.len() > MAX_NOTES_PER_JOB {
      let excess = j.notes.len() - MAX_NOTES_PER_JOB;
      j.notes.drain(0..excess);
    }
    j.pieces.shrink_to_fit();
    j.notes.shrink_to_fit();
  }
  for it in &mut store.inventory {
    it.quantity = sanitize_dimension(it.quantity, 0.0, 1_000_000.0);
    it.min_threshold = sanitize_dimension(it.min_threshold, 0.0, 1_000_000.0);
    it.unit_cost = sanitize_dimension(it.unit_cost, 0.0, 100_000.0);
    it.name.shrink_to_fit();
    it.notes.shrink_to_fit();
  }
  if store.chat.len() > MAX_CHAT_HISTORY {
    let excess = store.chat.len() - MAX_CHAT_HISTORY;
    store.chat.drain(0..excess);
  }
  if store.run_logs.len() > MAX_RUN_LOGS {
    let excess = store.run_logs.len() - MAX_RUN_LOGS;
    store.run_logs.drain(0..excess);
  }
  if store.incidents.len() > MAX_INCIDENTS {
    let excess = store.incidents.len() - MAX_INCIDENTS;
    store.incidents.drain(0..excess);
  }
  if store.alerts.len() > MAX_ALERTS {
    let excess = store.alerts.len() - MAX_ALERTS;
    store.alerts.drain(0..excess);
  }

  store.jobs.shrink_to_fit();
  store.inventory.shrink_to_fit();
  store.chat.shrink_to_fit();
  store.run_logs.shrink_to_fit();
  store.incidents.shrink_to_fit();
  store.alerts.shrink_to_fit();
  if store.live_table_json.len() > MAX_TABLE_STATE_BYTES {
    store.live_table_json = r#"{"tables":[],"lockedColor":null}"#.to_string();
  }
  store.live_table_json.shrink_to_fit();
  Ok(())
}

pub fn sweep_auth_memory(auth: &mut AuthState, now_ms: u64) -> bool {
  let before = auth.sessions.len();

  auth.sessions.retain(|_, sess| {
    if now_ms > sess.expires_ms {
      sess.token.zeroize();
      false
    } else {
      true
    }
  });

  if auth.sessions.len() > MAX_ACTIVE_SESSIONS {
    let overflow = auth.sessions.len() - MAX_ACTIVE_SESSIONS;

    let mut idle_victims: Vec<(u64, String)> = Vec::new();
    let mut active_victims: Vec<(u64, String)> = Vec::new();

    for (k, s) in &auth.sessions {
      if now_ms.saturating_sub(s.last_seen_ms) > ACTIVE_PIN_WINDOW_MS {
        idle_victims.push((s.last_seen_ms, k.clone()));
      } else {
        active_victims.push((s.last_seen_ms, k.clone()));
      }
    }

    idle_victims.sort_unstable_by_key(|(ts, _)| *ts);
    if idle_victims.len() < overflow {
      active_victims.sort_unstable_by_key(|(ts, _)| *ts);
    }

    for (_, key) in idle_victims
      .into_iter()
      .chain(active_victims.into_iter())
      .take(overflow)
    {
      if let Some(mut removed) = auth.sessions.remove(&key) {
        removed.token.zeroize();
      }
    }
  }

  auth
    .captchas
    .retain(|_, c| now_ms.saturating_sub(c.created_ms) <= 300_000);
  if auth.captchas.len() > MAX_PENDING_CAPTCHAS {
    auth.captchas.clear();
  }

  auth.failures.retain(|_, f| {
    f.locked_until_ms > 0 && now_ms < f.locked_until_ms + 600_000
  });
  if auth.failures.len() > MAX_RATE_LIMIT_KEYS {
    auth.failures.clear();
  }

  auth.sessions.shrink_to_fit();
  auth.captchas.shrink_to_fit();
  auth.failures.shrink_to_fit();

  auth.sessions.len() != before
}
