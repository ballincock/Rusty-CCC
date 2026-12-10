use rusqlite::{params, Connection, OpenFlags, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::time::Duration;
use serde::Serialize;

#[derive(Clone, Serialize)]
pub struct AuditEntry {
  pub seq: i64,
  pub timestamp_ms: u64,
  pub actor: String,
  pub action: String,
  pub target: String,
  pub details: String,
  pub prev_hash: String,
  pub entry_hash: String,
}

#[derive(Serialize)]
pub struct AuditVerifyReport {
  pub valid: bool,
  pub total_entries: usize,
  pub broken_at_seq: Option<i64>,
  pub head_hash: String,
}

const GENESIS_HASH: &str = "GENESIS_00000000000000000000000000000000";

fn hash_len_prefixed(hasher: &mut Sha256, bytes: &[u8]) {
  hasher.update((bytes.len() as u32).to_be_bytes());
  hasher.update(bytes);
}

fn compute_entry_hash(
  prev_hash: &str,
  timestamp_ms: u64,
  actor: &str,
  action: &str,
  target: &str,
  details: &str,
) -> String {
  let mut hasher = Sha256::new();
  hasher.update(b"THERMO_AUDIT_V1");
  hash_len_prefixed(&mut hasher, prev_hash.as_bytes());
  hasher.update(timestamp_ms.to_be_bytes());
  hash_len_prefixed(&mut hasher, actor.as_bytes());
  hash_len_prefixed(&mut hasher, action.as_bytes());
  hash_len_prefixed(&mut hasher, target.as_bytes());
  hash_len_prefixed(&mut hasher, details.as_bytes());
  format!("{:x}", hasher.finalize())
}

const AUDIT_COLS: &[&str] = &[
  "seq",
  "timestamp_ms",
  "actor",
  "action",
  "target",
  "details",
  "prev_hash",
  "entry_hash",
];

pub fn init_audit_table(conn: &Connection) -> rusqlite::Result<()> {
  let mut batch = crate::db::build_create_table_sql(
    "audit_log",
    &[
      "seq INTEGER PRIMARY KEY AUTOINCREMENT",
      "timestamp_ms INTEGER NOT NULL",
      "actor TEXT NOT NULL",
      "action TEXT NOT NULL",
      "target TEXT NOT NULL",
      "details TEXT NOT NULL",
      "prev_hash TEXT NOT NULL",
      "entry_hash TEXT NOT NULL",
    ],
    true,
  );
  batch.push_str(
    "\nCREATE TRIGGER IF NOT EXISTS audit_no_update
     BEFORE UPDATE ON audit_log
     BEGIN
         SELECT RAISE(ABORT, 'audit_log is append-only');
     END;
     CREATE TRIGGER IF NOT EXISTS audit_no_delete
     BEFORE DELETE ON audit_log
     BEGIN
         SELECT RAISE(ABORT, 'audit_log is append-only');
     END;",
  );
  conn.execute_batch(&batch)
}

pub fn append_audit_event(
  db_path: &str,
  timestamp_ms: u64,
  actor: &str,
  action: &str,
  target: &str,
  details: &str,
) {
  let Ok(mut conn) = Connection::open(db_path) else {
    eprintln!("[AUDIT ERROR] Failed to open SQLite DB at {}", db_path);
    return;
  };
  let _ = conn.busy_timeout(Duration::from_millis(3000));
  if let Err(e) = init_audit_table(&conn) {
    eprintln!("[AUDIT ERROR] Failed to init audit_log: {}", e);
    return;
  }

  let Ok(tx) = conn.transaction_with_behavior(TransactionBehavior::Immediate) else {
    eprintln!("[AUDIT ERROR] Failed to start IMMEDIATE audit transaction");
    return;
  };

  let (prev_sql, prev_vals) = crate::db::SqlAssembler::table("audit_log")
    .cols(&["entry_hash"])
    .order("seq DESC")
    .limit_rows(1)
    .build_select();

  let prev_hash: String = tx
    .query_row(
      &prev_sql,
      rusqlite::params_from_iter(prev_vals),

      |row| row.get(0),
    )
    .unwrap_or_else(|_| GENESIS_HASH.to_string());

  let entry_hash = compute_entry_hash(
    &prev_hash,
    timestamp_ms,
    actor,
    action,
    target,
    details,
  );

  let ins_sql = crate::db::SqlAssembler::table("audit_log")
    .cols(&AUDIT_COLS[1..])
    .build_insert();

  if let Err(e) = tx.execute(
    &ins_sql,
    params![
      timestamp_ms as i64,
      actor,
      action,
      target,
      details,
      prev_hash,
      entry_hash
    ],
  ) {
    eprintln!("[AUDIT ERROR] Failed to insert audit row: {}", e);
    return;
  }

  if let Err(e) = tx.commit() {
    eprintln!("[AUDIT ERROR] Failed to commit audit row: {}", e);
  }
}

pub fn list_recent_audit(db_path: &str, limit: usize) -> Vec<AuditEntry> {
  let safe_limit = limit.clamp(1, 500) as i64;
  let Ok(conn) = Connection::open_with_flags(
    db_path,
    OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
  ) else {
    return Vec::new();
  };
  let _ = conn.busy_timeout(Duration::from_millis(1500));

  let (sql, vals) = crate::db::SqlAssembler::table("audit_log")
    .cols(AUDIT_COLS)
    .order("seq DESC")
    .limit_rows(safe_limit)
    .build_select();

  let mut stmt = match conn.prepare(&sql) {
    Ok(s) => s,
    Err(_) => return Vec::new(),
  };

  let rows = stmt.query_map(rusqlite::params_from_iter(vals), |r| {
    Ok(AuditEntry {
      seq: r.get(0)?,
      timestamp_ms: r.get::<_, i64>(1)?.max(0) as u64,
      actor: r.get(2)?,
      action: r.get(3)?,
      target: r.get(4)?,
      details: r.get(5)?,
      prev_hash: r.get(6)?,
      entry_hash: r.get(7)?,
    })
  });

  match rows {
    Ok(iter) => iter.filter_map(Result::ok).collect(),
    Err(_) => Vec::new(),
  }
}

fn ct_eq_str(a: &str, b: &str) -> bool {
  if a.len() != b.len() {
    return false;
  }
  let mut diff = 0u8;
  for (x, y) in a.bytes().zip(b.bytes()) {
    diff |= x ^ y;
  }
  diff == 0
}

pub fn verify_audit_chain(db_path: &str) -> AuditVerifyReport {
  let fail = |total: usize, broken_seq: Option<i64>, head: String| AuditVerifyReport {
    valid: false,
    total_entries: total,
    broken_at_seq: broken_seq,
    head_hash: head,
  };

  let Ok(conn) = Connection::open_with_flags(
    db_path,
    OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
  ) else {
    return fail(0, Some(0), String::new());
  };
  let _ = conn.busy_timeout(Duration::from_millis(1500));

  let (sql, vals) = crate::db::SqlAssembler::table("audit_log")
    .cols(AUDIT_COLS)
    .order("seq ASC")
    .build_select();

  let mut stmt = match conn.prepare(&sql) {
    Ok(s) => s,
    Err(_) => return fail(0, Some(0), String::new()),
  };

  let mut expected_prev = GENESIS_HASH.to_string();
  let mut expected_seq: i64 = 1;
  let mut count: usize = 0;

  let Ok(rows) = stmt.query_map(rusqlite::params_from_iter(vals), |r| {
    Ok((
      r.get::<_, i64>(0)?,
      r.get::<_, i64>(1)?,
      r.get::<_, String>(2)?,
      r.get::<_, String>(3)?,
      r.get::<_, String>(4)?,
      r.get::<_, String>(5)?,
      r.get::<_, String>(6)?,
      r.get::<_, String>(7)?,
    ))
  }) else {
    return fail(0, Some(0), String::new());
  };

  for row_res in rows {
    let Ok((seq, ts_raw, actor, action, target, details, prev_hash, entry_hash)) = row_res else {
      return fail(count, Some(expected_seq), expected_prev);
    };
    count += 1;

    if seq != expected_seq || ts_raw < 0 {
      return fail(count, Some(seq), entry_hash);
    }

    let recomputed = compute_entry_hash(
      &expected_prev,
      ts_raw as u64,
      &actor,
      &action,
      &target,
      &details,
    );
    if !ct_eq_str(&prev_hash, &expected_prev) || !ct_eq_str(&entry_hash, &recomputed) {
      return fail(count, Some(seq), entry_hash);
    }

    expected_prev = entry_hash;
    expected_seq += 1;
  }

  AuditVerifyReport {
    valid: true,
    total_entries: count,
    broken_at_seq: None,
    head_hash: expected_prev,
  }
}
