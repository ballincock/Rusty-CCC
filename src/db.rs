use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::sync::Mutex;

const STORE_FILE: &str = "thermo_rs_data.json";

#[derive(Clone, Serialize, Deserialize)]
pub struct UserAccount {
    pub id: i64,
    pub username: String,
    pub salt_hex: String,
    pub pass_hash_hex: String,
    pub pin_hash_hex: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PieceRecord {
    pub id: i64,
    pub width: f64,
    pub height: f64,
    pub quantity: i64,
    pub completed_qty: i64,
    pub color: String,
    pub wood_grain: bool,
    pub vertical_grain: bool,
    pub is_drawer: bool,
    pub is_slab: bool,
    pub is_hamper: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct NoteRecord {
    pub id: i64,
    pub note_text: String,
    pub created_at: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct JobRecord {
    pub id: i64,
    pub job_name: String,
    pub job_number: String,
    pub creation_date: String,
    pub installation_date: String,
    pub thermofoil_ready_date: String,
    pub paintable_mdf: bool,
    pub status: String,
    pub pieces: Vec<PieceRecord>,
    pub notes: Vec<NoteRecord>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct InventoryItem {
    pub id: i64,
    pub name: String,
    pub category: String,
    pub quantity: f64,
    pub unit: String,
    pub min_threshold: f64,
    pub notes: String,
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
}

#[derive(Clone, Serialize, Deserialize)]
pub struct IncidentLogEntry {
    pub id: i64,
    pub job_id: i64,
    pub job_number: String,
    pub job_name: String,
    pub kind: String, // "go_back" | "service_call"
    pub reason: String,
    pub ccc_fault: bool,
    pub created_at: String,
    pub timestamp_ms: u64,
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
        }
    }
}

pub fn load_store() -> Mutex<ThermoStore> {
    let store = fs::read_to_string(STORE_FILE)
        .ok()
        .and_then(|s| serde_json::from_str::<ThermoStore>(&s).ok())
        .unwrap_or_default();
    Mutex::new(store)
}

fn harden_store_acl(path: &str) {
    #[cfg(windows)]
    if let Ok(user) = std::env::var("USERNAME") {
        let p = path.to_string();
        std::thread::spawn(move || {
            let grant = format!("{}:(F)", user);
            let _ = std::process::Command::new("icacls")
                .args([&p, "/inheritance:r", "/grant:r", &grant])
                .creation_flags(0x08000000)
                .output();
        });
    }
}

pub fn save_store(store: &mut ThermoStore) {
    let _ = crate::security::memory::compact_thermo_store(store);
    if let Ok(json) = serde_json::to_string_pretty(store) {
        let tmp = format!("{}.tmp", STORE_FILE);
        if fs::write(&tmp, json).is_ok() && fs::rename(&tmp, STORE_FILE).is_ok() {
            harden_store_acl(STORE_FILE);
        }
    }
}

pub fn parse_pieces(raw: &str, paintable: bool, store: &mut ThermoStore) -> Vec<PieceRecord> {
    let mut out = Vec::new();
    for item in raw.split(';').filter(|s| !s.trim().is_empty()) {
        let f: Vec<&str> = item.split('|').collect();
        if f.len() >= 4 {
            let w: f64 = f.first().and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let h: f64 = f.get(1).and_then(|v| v.parse().ok()).unwrap_or(0.0);
            if w > 0.0 && h > 0.0 {
                let id = store.next_id;
                store.next_id += 1;
                let raw_color = f.get(3).map(|v| v.trim()).unwrap_or("");
                let color = if paintable {
                    "Paintable".to_string()
                } else if raw_color.is_empty() {
                    "White".to_string()
                } else {
                    raw_color.to_string()
                };
                out.push(PieceRecord {
                    id,
                    width: w,
                    height: h,
                    quantity: f.get(2).and_then(|v| v.parse::<i64>().ok()).unwrap_or(1).max(1),
                    completed_qty: 0,
                    color,
                    wood_grain: f.get(4).map(|v| *v == "1").unwrap_or(false),
                    vertical_grain: f.get(5).map(|v| *v == "1").unwrap_or(false),
                    is_drawer: f.get(6).map(|v| *v == "1").unwrap_or(false),
                    is_slab: f.get(7).map(|v| *v == "1").unwrap_or(false),
                    is_hamper: f.get(8).map(|v| *v == "1").unwrap_or(false),
                });
            }
        }
    }
    out
}

pub fn save_job(store: &mut ThermoStore, edit_id: Option<i64>, form: &HashMap<String, String>) {
    let name = form.get("job_name").cloned().unwrap_or_default();
    let num = form.get("job_number").cloned().unwrap_or_default();
    let inst = form.get("installation_date").cloned().unwrap_or_default();
    let thermo = form.get("thermofoil_ready_date").cloned().unwrap_or_default();
    let paint = form.get("paintable_mdf").map(|v| v == "1").unwrap_or(false);
    let pieces_raw = form.get("pieces").cloned().unwrap_or_default();
    let pieces = parse_pieces(&pieces_raw, paint, store);

    if let Some(id) = edit_id {
        if let Some(j) = store.jobs.iter_mut().find(|j| j.id == id) {
            j.job_name = name;
            j.job_number = num;
            j.installation_date = inst;
            j.thermofoil_ready_date = thermo;
            j.paintable_mdf = paint;
            j.pieces = pieces;
        }
    } else {
        let id = store.next_id;
        store.next_id += 1;
        store.jobs.insert(0, JobRecord {
            id,
            job_name: name,
            job_number: num,
            creation_date: Local::now().format("%Y-%m-%d").to_string(),
            installation_date: inst,
            thermofoil_ready_date: thermo,
            paintable_mdf: paint,
            status: "active".to_string(),
            pieces,
            notes: Vec::new(),
        });
    }
    save_store(store);
}
