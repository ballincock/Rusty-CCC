use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{fs, sync::Mutex};

#[derive(
  Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum UserRole {
  #[default]
  Operator,
  Lead,
  Admin,
}

#[derive(
  Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
  #[default]
  Active,
  ReworkRequired,
  Completed,
  Archived,
}

impl JobStatus {
  pub fn is_open(self) -> bool {
    matches!(self, JobStatus::Active | JobStatus::ReworkRequired)
  }

  pub fn from_filter(s: &str) -> Self {
    match s.trim().to_ascii_lowercase().as_str() {
      "completed" => JobStatus::Completed,
      "archived" => JobStatus::Archived,
      "rework_required" => JobStatus::ReworkRequired,
      _ => JobStatus::Active,
    }
  }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ShopAlert {
  pub id: i64,
  pub item_id: i64,
  pub item_name: String,
  pub message: String,
  pub created_at: String,
  pub acknowledged: bool,
}

#[derive(
  Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum IncidentKind {
  #[default]
  GoBack,
  ServiceCall,
}

impl IncidentKind {
  pub fn label(self) -> &'static str {
    match self {
      IncidentKind::GoBack => "Go Back",
      IncidentKind::ServiceCall => "Service Call",
    }
  }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct UserAccount {
  pub id: i64,
  pub username: String,
  pub salt_hex: String,
  pub pass_hash_hex: String,
  pub pin_hash_hex: Option<String>,
  pub recovery_code_hash: String,
  pub created_at: String,
  #[serde(default)]
  pub role: UserRole,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PieceRecord {
  pub id: i64,
  pub width: f64,
  pub height: f64,
  pub quantity: i64,
  pub completed_qty: i64,
  #[serde(default)]
  pub color: String,
  #[serde(default)]
  pub part_type: String,
  #[serde(default)]
  pub wood_grain: bool,
  #[serde(default)]
  pub vertical_grain: bool,
  #[serde(default)]
  pub is_drawer: bool,
  #[serde(default)]
  pub is_slab: bool,
  #[serde(default)]
  pub is_hamper: bool,
  #[serde(default)]
  pub handle_position: String,
  #[serde(default)]
  pub lock_grain: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct NoteRecord {
  pub id: i64,
  pub note_text: String,
  pub created_at: String,
  #[serde(default)]
  pub author: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct JobRecord {
  pub id: i64,
  pub job_name: String,
  pub job_number: String,
  #[serde(default)]
  pub creation_date: String,
  #[serde(default)]
  pub installation_date: String,
  #[serde(default)]
  pub thermofoil_ready_date: String,
  #[serde(default)]
  pub paintable_mdf: bool,
  #[serde(default)]
  pub color_verified: bool,
  #[serde(default)]
  pub quote_price: f64,
  #[serde(default)]
  pub status: JobStatus,
  #[serde(default)]
  pub pieces: Vec<PieceRecord>,
  #[serde(default)]
  pub notes: Vec<NoteRecord>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct InventoryItem {
  pub id: i64,
  pub name: String,
  pub category: String,
  pub quantity: f64,
  #[serde(default)]
  pub initial_quantity: f64,
  pub unit: String,
  pub min_threshold: f64,
  #[serde(default)]
  pub unit_cost: f64,
  #[serde(default)]
  pub notes: String,
  pub updated_at: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ChatMessage {
  pub id: i64,
  pub username: String,
  pub recipient: String,
  pub message: String,
  pub created_at: String,
  pub seen_by: Vec<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct RunLogEntry {
  pub id: i64,
  pub job_id: i64,
  pub job_number: String,
  pub color: String,
  pub pieces_count: i64,
  pub sq_ft: f64,
  pub tables_count: i64,
  pub timestamp_ms: u64,
  #[serde(default)]
  pub operator: String,
  #[serde(default)]
  pub material_cost: f64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct IncidentLogEntry {
  pub id: i64,
  pub job_id: i64,
  pub job_number: String,
  pub job_name: String,
  pub kind: IncidentKind,
  pub reason: String,
  pub ccc_fault: bool,
  pub created_at: String,
  pub timestamp_ms: u64,
  #[serde(default)]
  pub reported_by: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ThermoStore {
  pub next_id: i64,
  pub users: Vec<UserAccount>,
  pub jobs: Vec<JobRecord>,
  pub inventory: Vec<InventoryItem>,
  pub chat: Vec<ChatMessage>,
  pub live_table_json: String,
  #[serde(default)]
  pub run_logs: Vec<RunLogEntry>,
  #[serde(default)]
  pub incidents: Vec<IncidentLogEntry>,
  #[serde(default)]
  pub alerts: Vec<ShopAlert>,
}

impl Default for ThermoStore {
  fn default() -> Self {
    Self {
      next_id: 1,
      users: Vec::new(),
      jobs: Vec::new(),
      inventory: Vec::new(),
      chat: Vec::new(),
      live_table_json: r#"{"tables":[],"lockedColor":null}"#.to_string(),
      run_logs: Vec::new(),
      incidents: Vec::new(),
      alerts: Vec::new(),
    }
  }
}

pub const SQLITE_DB_FILE: &str = "thermo_rs.db";
const LEGACY_JSON_FILE: &str = "thermo_rs_data.json";

fn open_wal_db() -> rusqlite::Result<rusqlite::Connection> {
  let conn = rusqlite::Connection::open(SQLITE_DB_FILE)?;
  conn.execute_batch(
    "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = FULL;
         PRAGMA foreign_keys = ON;
         CREATE TABLE IF NOT EXISTS store_snapshot (
             id INTEGER PRIMARY KEY CHECK (id = 1),
             payload_json TEXT NOT NULL,
             updated_at_ms INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS jobs_index (
             id INTEGER PRIMARY KEY,
             job_number TEXT NOT NULL,
             job_name TEXT NOT NULL,
             status TEXT NOT NULL,
             total_pcs INTEGER NOT NULL,
             done_pcs INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS inventory_index (
             id INTEGER PRIMARY KEY,
             name TEXT NOT NULL,
             category TEXT NOT NULL,
             quantity REAL NOT NULL,
             min_threshold REAL NOT NULL
         );",
  )?;
  let _ = crate::security::audit::init_audit_table(&conn);
  harden_store_acl(SQLITE_DB_FILE);
  Ok(conn)
}

pub fn load_store() -> Mutex<ThermoStore> {
  if let Ok(conn) = open_wal_db() {
    if let Ok(json_str) = conn.query_row(
      "SELECT payload_json FROM store_snapshot WHERE id = 1",
      [],
      |row| row.get::<_, String>(0),
    ) {
      if let Ok(parsed) = serde_json::from_str::<ThermoStore>(&json_str) {
        return Mutex::new(parsed);
      }
      if let Ok(mut parsed) = serde_json::from_str::<ThermoStore>(&json_str) {
        if !parsed.users.is_empty()
          && !parsed.users.iter().any(|u| u.role == UserRole::Admin)
        {
          parsed.users[0].role = UserRole::Admin;
          save_store(&mut parsed);
        }
        return Mutex::new(parsed);
      }
    }
  }

  let mut migrated: ThermoStore = fs::read_to_string(LEGACY_JSON_FILE)
    .ok()
    .and_then(|s| serde_json::from_str(&s).ok())
    .unwrap_or_default();
  save_store(&mut migrated);
  Mutex::new(migrated)
}

pub fn save_store(store: &mut ThermoStore) {
  let _ = crate::security::memory::compact_thermo_store(store);
  let Ok(json_str) = serde_json::to_string(store) else {
    return;
  };
  let Ok(mut conn) = open_wal_db() else { return };

  let now = std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .unwrap_or_default()
    .as_millis() as i64;

  let Ok(tx) = conn.transaction() else { return };
  let _ = tx.execute(
        "INSERT INTO store_snapshot (id, payload_json, updated_at_ms)
         VALUES (1, ?1, ?2)
         ON CONFLICT(id) DO UPDATE SET payload_json = excluded.payload_json, updated_at_ms = excluded.updated_at_ms",
        rusqlite::params![json_str, now],
    );

  let _ = tx.execute("DELETE FROM jobs_index", []);
  for j in &store.jobs {
    let total_pcs: i64 = j.pieces.iter().map(|p| p.quantity).sum();
    let done_pcs: i64 = j.pieces.iter().map(|p| p.completed_qty).sum();
    let st_str = format!("{:?}", j.status);
    let _ = tx.execute(
            "INSERT INTO jobs_index (id, job_number, job_name, status, total_pcs, done_pcs)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params![j.id, j.job_number, j.job_name, st_str, total_pcs, done_pcs],
        );
  }

  let _ = tx.execute("DELETE FROM inventory_index", []);
  for it in &store.inventory {
    let _ = tx.execute(
            "INSERT INTO inventory_index (id, name, category, quantity, min_threshold)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![it.id, it.name, it.category, it.quantity, it.min_threshold],
        );
  }

  let _ = tx.commit();
}

pub fn harden_store_acl(path: &str) {
  #[cfg(windows)]
  {
    if let Ok(user) = std::env::var("USERNAME") {
      let clean_user: String = user
        .chars()
        .filter(|c| {
          c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || *c == '.'
        })
        .collect();
      if !clean_user.is_empty() {
        let grant = format!("{}:F", clean_user);
        let _ = std::process::Command::new("icacls")
          .args([path, "/inheritance:r", "/grant:r", &grant])
          .creation_flags(0x08000000)
          .output();
      }
    }
  }
  #[cfg(unix)]
  {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
  }
}

pub fn create_hot_backup() -> Result<String, String> {
  let _ = fs::create_dir_all("backups");
  let date_tag = chrono::Local::now().format("%Y-%m-%d_%H%M%S").to_string();
  let dest = format!("backups/thermo_{}.db", date_tag);

  let conn = open_wal_db().map_err(|e| format!("DB open failed: {}", e))?;
  let sql = format!("VACUUM INTO '{}'", dest.replace('\'', "''"));
  conn
    .execute(&sql, [])
    .map_err(|e| format!("VACUUM INTO failed: {}", e))?;

  harden_store_acl(&dest);

  if let Ok(entries) = fs::read_dir("backups") {
    let mut files: Vec<String> = entries
      .flatten()
      .filter_map(|e| e.path().to_str().map(|s| s.to_string()))
      .filter(|s| s.ends_with(".db"))
      .collect();
    files.sort();
    if files.len() > 30 {
      for old in &files[..files.len() - 30] {
        let _ = fs::remove_file(old);
      }
    }
  }
  Ok(dest)
}
