use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{fmt, fs, sync::Mutex};
use zeroize::Zeroize;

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

  pub fn try_from_filter(s: &str) -> Option<Self> {
    match s.trim().to_ascii_lowercase().as_str() {
      "active" => Some(JobStatus::Active),
      "rework_required" => Some(JobStatus::ReworkRequired),
      "completed" => Some(JobStatus::Completed),
      "archived" => Some(JobStatus::Archived),
      _ => None,
    }
  }

  pub fn from_filter(s: &str) -> Self {
    Self::try_from_filter(s).unwrap_or(JobStatus::Active)
  }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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

impl fmt::Debug for UserAccount {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("UserAccount")
      .field("id", &self.id)
      .field("username", &self.username)
      .field("role", &self.role)
      .field("created_at", &self.created_at)
      .field("secrets", &"[REDACTED]")
      .finish()
  }
}

impl Drop for UserAccount {
  fn drop(&mut self) {
    self.salt_hex.zeroize();
    self.pass_hash_hex.zeroize();
    if let Some(pin) = &mut self.pin_hash_hex {
      pin.zeroize();
    }
    self.recovery_code_hash.zeroize();
  }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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

impl PieceRecord {
  pub fn area_sqft(&self) -> f64 {
    (self.width * self.height) / 144.0
  }

  pub fn remaining_qty(&self) -> i64 {
    (self.quantity - self.completed_qty).max(0)
  }

  pub fn is_complete(&self) -> bool {
    self.completed_qty >= self.quantity
  }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NoteRecord {
  pub id: i64,
  pub note_text: String,
  pub created_at: String,
  #[serde(default)]
  pub author: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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

impl JobRecord {
  pub fn total_sqft(&self) -> f64 {
    self
      .pieces
      .iter()
      .map(|p| p.area_sqft() * (p.quantity.max(0) as f64))
      .sum()
  }

  pub fn remaining_pieces(&self) -> i64 {
    self.pieces.iter().map(|p| p.remaining_qty()).sum()
  }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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

impl InventoryItem {
  pub fn is_low_stock(&self) -> bool {
    self.quantity <= self.min_threshold
  }

  pub fn line_value(&self) -> f64 {
    if !self.quantity.is_finite() || !self.unit_cost.is_finite() {
      return 0.0;
    }
    (self.quantity * self.unit_cost).max(0.0)
  }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatMessage {
  pub id: i64,
  pub username: String,
  pub recipient: String,
  pub message: String,
  pub created_at: String,
  #[serde(default)]
  pub seen_by: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Debug, Serialize, Deserialize)]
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

fn default_live_table_json() -> String {
  r#"{"tables":[],"lockedColor":null}"#.to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ThermoStore {
  pub next_id: i64,
  #[serde(default)]
  pub users: Vec<UserAccount>,
  #[serde(default)]
  pub jobs: Vec<JobRecord>,
  #[serde(default)]
  pub inventory: Vec<InventoryItem>,
  #[serde(default)]
  pub chat: Vec<ChatMessage>,
  #[serde(default = "default_live_table_json")]
  pub live_table_json: String,
  #[serde(default)]
  pub run_logs: Vec<RunLogEntry>,
  #[serde(default)]
  pub incidents: Vec<IncidentLogEntry>,
  #[serde(default)]
  pub alerts: Vec<ShopAlert>,
}

impl ThermoStore {
  pub fn alloc_id(&mut self) -> i64 {
    let max_existing = self
      .users
      .iter()
      .map(|u| u.id)
      .chain(self.jobs.iter().map(|j| j.id))
      .chain(self.inventory.iter().map(|i| i.id))
      .chain(self.chat.iter().map(|c| c.id))
      .chain(self.run_logs.iter().map(|r| r.id))
      .chain(self.incidents.iter().map(|inc| inc.id))
      .chain(self.alerts.iter().map(|a| a.id))
      .max()
      .unwrap_or(0);

    if self.next_id <= max_existing {
      self.next_id = max_existing + 1;
    }
    let assigned = self.next_id;
    self.next_id += 1;
    assigned
  }
}

impl Default for ThermoStore {
  fn default() -> Self {
    Self {
      next_id: 1,
      users: Vec::new(),
      jobs: Vec::new(),
      inventory: Vec::new(),
      chat: Vec::new(),
      live_table_json: default_live_table_json(),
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
  conn.busy_timeout(std::time::Duration::from_millis(3000))?;
  conn.execute_batch(
    "PRAGMA journal_mode = WAL;
     PRAGMA synchronous = FULL;
     PRAGMA foreign_keys = ON;
     PRAGMA temp_store = MEMORY;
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
      if let Ok(mut parsed) = serde_json::from_str::<ThermoStore>(&json_str) {
        if !parsed.users.is_empty()
          && !parsed.users.iter().any(|u| u.role == UserRole::Admin)
        {
          parsed.users[0].role = UserRole::Admin;
          save_store(&mut parsed);
        }
        return Mutex::new(parsed);
      } else {
        eprintln!("[DB ERROR] Failed to deserialize store_snapshot JSON!");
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

fn try_save_store(store: &mut ThermoStore) -> Result<(), String> {
  crate::security::memory::compact_thermo_store(store)
    .map_err(|e| format!("Store compaction limit: {}", e))?;

  let json_str = serde_json::to_string(store)
    .map_err(|e| format!("JSON serialize error: {}", e))?;

  let mut conn = open_wal_db().map_err(|e| format!("DB open error: {}", e))?;
  let now = std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .unwrap_or_default()
    .as_millis() as i64;

  let tx = conn
    .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
    .map_err(|e| format!("TX start error: {}", e))?;

  tx.execute(
    "INSERT INTO store_snapshot (id, payload_json, updated_at_ms)
     VALUES (1, ?1, ?2)
     ON CONFLICT(id) DO UPDATE SET payload_json = excluded.payload_json, updated_at_ms = excluded.updated_at_ms",
    rusqlite::params![json_str, now],
  )
  .map_err(|e| format!("Snapshot upsert error: {}", e))?;

  tx.execute("DELETE FROM jobs_index", [])
    .map_err(|e| format!("jobs_index clear error: {}", e))?;
  {
    let mut stmt = tx
      .prepare(
        "INSERT INTO jobs_index (id, job_number, job_name, status, total_pcs, done_pcs)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
      )
      .map_err(|e| format!("jobs_index prepare error: {}", e))?;
    for j in &store.jobs {
      let total_pcs: i64 = j.pieces.iter().map(|p| p.quantity).sum();
      let done_pcs: i64 = j.pieces.iter().map(|p| p.completed_qty).sum();
      let st_str = format!("{:?}", j.status);
      stmt
        .execute(rusqlite::params![
          j.id,
          j.job_number,
          j.job_name,
          st_str,
          total_pcs,
          done_pcs
        ])
        .map_err(|e| format!("jobs_index insert error: {}", e))?;
    }
  }

  tx.execute("DELETE FROM inventory_index", [])
    .map_err(|e| format!("inventory_index clear error: {}", e))?;
  {
    let mut stmt = tx
      .prepare(
        "INSERT INTO inventory_index (id, name, category, quantity, min_threshold)
         VALUES (?1, ?2, ?3, ?4, ?5)",
      )
      .map_err(|e| format!("inventory_index prepare error: {}", e))?;
    for it in &store.inventory {
      stmt
        .execute(rusqlite::params![
          it.id,
          it.name,
          it.category,
          it.quantity,
          it.min_threshold
        ])
        .map_err(|e| format!("inventory_index insert error: {}", e))?;
    }
  }

  tx.commit().map_err(|e| format!("TX commit error: {}", e))?;
  harden_store_acl(SQLITE_DB_FILE);
  Ok(())
}

pub fn save_store(store: &mut ThermoStore) {
  if let Err(e) = try_save_store(store) {
    eprintln!("[DB SAVE ERROR] {}", e);
  }
}

pub fn harden_store_acl(path: &str) {
  let targets = [
    path.to_string(),
    format!("{}-wal", path),
    format!("{}-shm", path),
  ];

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
        for t in &targets {
          if std::path::Path::new(t).exists() {
            let _ = std::process::Command::new("icacls")
              .args([t, "/inheritance:r", "/grant:r", &grant])
              .creation_flags(0x08000000)
              .output();
          }
        }
      }
    }
  }
  #[cfg(unix)]
  {
    use std::os::unix::fs::PermissionsExt;
    for t in &targets {
      if std::path::Path::new(t).exists() {
        let _ = fs::set_permissions(t, fs::Permissions::from_mode(0o600));
      }
    }
  }
}

pub fn create_hot_backup() -> Result<String, String> {
  fs::create_dir_all("backups")
    .map_err(|e| format!("Backup dir error: {}", e))?;
  #[cfg(unix)]
  {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions("backups", fs::Permissions::from_mode(0o700));
  }

  let date_tag = chrono::Local::now().format("%Y-%m-%d_%H%M%S").to_string();
  let dest = format!("backups/thermo_{}.db", date_tag);

  let conn = open_wal_db().map_err(|e| format!("DB open failed: {}", e))?;
  conn
    .execute("VACUUM INTO ?1", rusqlite::params![&dest])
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
