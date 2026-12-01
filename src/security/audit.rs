use rusqlite::{params, Connection};
use serde::Serialize;
use sha2::{Digest, Sha256};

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

fn compute_entry_hash(
    prev_hash: &str,
    timestamp_ms: u64,
    actor: &str,
    action: &str,
    target: &str,
    details: &str,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(prev_hash.as_bytes());
    hasher.update(b"|");
    hasher.update(timestamp_ms.to_string().as_bytes());
    hasher.update(b"|");
    hasher.update(actor.as_bytes());
    hasher.update(b"|");
    hasher.update(action.as_bytes());
    hasher.update(b"|");
    hasher.update(target.as_bytes());
    hasher.update(b"|");
    hasher.update(details.as_bytes());
    format!("{:x}", hasher.finalize())
}

pub fn init_audit_table(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS audit_log (
            seq INTEGER PRIMARY KEY AUTOINCREMENT,
            timestamp_ms INTEGER NOT NULL,
            actor TEXT NOT NULL,
            action TEXT NOT NULL,
            target TEXT NOT NULL,
            details TEXT NOT NULL,
            prev_hash TEXT NOT NULL,
            entry_hash TEXT NOT NULL
        );",
    )
}

pub fn append_audit_event(
    db_path: &str,
    timestamp_ms: u64,
    actor: &str,
    action: &str,
    target: &str,
    details: &str,
) {
    let Ok(conn) = Connection::open(db_path) else { return };
    let _ = init_audit_table(&conn);

    let prev_hash: String = conn
        .query_row(
            "SELECT entry_hash FROM audit_log ORDER BY seq DESC LIMIT 1",
            [],

            |row| row.get(0),
        )
        .unwrap_or_else(|_| "GENESIS_00000000000000000000000000000000".to_string());

    let entry_hash = compute_entry_hash(&prev_hash, timestamp_ms, actor, action, target, details);
    let _ = conn.execute(
        "INSERT INTO audit_log (timestamp_ms, actor, action, target, details, prev_hash, entry_hash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            timestamp_ms as i64,
            actor,
            action,
            target,
            details,
            prev_hash,
            entry_hash
        ],
    );
}

pub fn list_recent_audit(db_path: &str, limit: usize) -> Vec<AuditEntry> {
    let Ok(conn) = Connection::open(db_path) else { return Vec::new() };
    let _ = init_audit_table(&conn);
    let mut stmt = match conn.prepare(
        "SELECT seq, timestamp_ms, actor, action, target, details, prev_hash, entry_hash
         FROM audit_log ORDER BY seq DESC LIMIT ?1",
    ) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let rows = stmt.query_map(params![limit as i64], |r| {
        Ok(AuditEntry {
            seq: r.get(0)?,
            timestamp_ms: r.get::<_, i64>(1)? as u64,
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

pub fn verify_audit_chain(db_path: &str) -> AuditVerifyReport {
    let Ok(conn) = Connection::open(db_path) else {
        return AuditVerifyReport {
            valid: false,
            total_entries: 0,
            broken_at_seq: Some(0),
            head_hash: String::new(),
        };
    };
    let _ = init_audit_table(&conn);
    let mut stmt = match conn.prepare(
        "SELECT seq, timestamp_ms, actor, action, target, details, prev_hash, entry_hash
         FROM audit_log ORDER BY seq ASC",
    ) {
        Ok(s) => s,
        Err(_) => {
            return AuditVerifyReport {
                valid: false,
                total_entries: 0,
                broken_at_seq: Some(0),
                head_hash: String::new(),
            }
        }
    };

    let mut expected_prev = "GENESIS_00000000000000000000000000000000".to_string();
    let mut count = 0usize;

    let iter = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)? as u64,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, String>(6)?,
            r.get::<_, String>(7)?,
        ))
    });

    if let Ok(rows) = iter {
        for row in rows.flatten() {
            let (seq, ts, actor, action, target, details, prev_hash, entry_hash) = row;
            count += 1;
            let recomputed = compute_entry_hash(&expected_prev, ts, &actor, &action, &target, &details);
            if prev_hash != expected_prev || entry_hash != recomputed {
                return AuditVerifyReport {
                    valid: false,
                    total_entries: count,
                    broken_at_seq: Some(seq),
                    head_hash: entry_hash,
                };
            }
            expected_prev = entry_hash;
        }
    }

    AuditVerifyReport {
        valid: true,
        total_entries: count,
        broken_at_seq: None,
        head_hash: expected_prev,
    }
}
