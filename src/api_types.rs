use crate::db::{IncidentKind, JobStatus};
use axum::{
  http::StatusCode,
  response::{IntoResponse, Json, Response},
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Serialize)]
pub struct ApiErrorBody {
  pub code: &'static str,
  pub error: String,
}

#[derive(Debug)]
pub struct ApiError {
  pub status: StatusCode,
  pub code: &'static str,
  pub message: String,
}

impl ApiError {
  pub fn bad_request(code: &'static str, msg: impl Into<String>) -> Self {
    Self {
      status: StatusCode::BAD_REQUEST,
      code,
      message: msg.into(),
    }
  }
  pub fn not_found(code: &'static str, msg: impl Into<String>) -> Self {
    Self {
      status: StatusCode::NOT_FOUND,
      code,
      message: msg.into(),
    }
  }
}

impl IntoResponse for ApiError {
  fn into_response(self) -> Response {
    (
      self.status,
      Json(ApiErrorBody {
        code: self.code,
        error: self.message,
      }),
    )
      .into_response()
  }
}

#[derive(Debug, Deserialize)]
pub struct PieceInputDto {
  pub width: f64,
  pub height: f64,
  pub quantity: i64,
  #[serde(default)]
  pub color: String,
  #[serde(default = "default_part")]
  pub part_type: String,
  #[serde(default)]
  pub is_slab: bool,
  #[serde(default = "default_handle")]
  pub handle_position: String,
  #[serde(default)]
  pub lock_grain: bool,
  #[serde(default)]
  pub vertical_grain: bool,
  #[serde(default)]
  pub bay_index: i64,
  #[serde(default)]
  pub wall_index: i64,
  #[serde(default)]
  pub zone: String,
  #[serde(default)]
  pub overlay_type: String,
  #[serde(default)]
  pub door_profile: String,
  #[serde(default)]
  pub hinge_side: String,
  #[serde(default)]
  pub interior_type: String,
  #[serde(default)]
  pub elevation_aff_in: f64,
}

fn default_part() -> String {
  "Door".into()
}
fn default_handle() -> String {
  "None".into()
}

#[derive(Debug, Deserialize)]
pub struct JobUpsertRequest {
  pub job_name: String,
  pub job_number: String,
  #[serde(default)]
  pub installation_date: String,
  #[serde(default)]
  pub thermofoil_ready_date: String,
  #[serde(default)]
  pub color_verified: bool,
  #[serde(default)]
  pub quote_price: f64,
  #[serde(default)]
  pub pieces: Vec<PieceInputDto>,
  #[serde(default)]
  pub room_width_in: f64,
  #[serde(default)]
  pub room_depth_in: f64,
  #[serde(default)]
  pub ceiling_height_in: f64,
}

fn has_illegal_control_chars(s: &str) -> bool {
  s.chars().any(|c| c.is_control() && c != ' ')
}

impl JobUpsertRequest {
  pub fn validate(&self) -> Result<(), ApiError> {
    let name = self.job_name.trim();
    let num = self.job_number.trim();
    if name.is_empty() || num.is_empty() {
      return Err(ApiError::bad_request(
        "MISSING_JOB_FIELDS",
        "Job Name and Job # are required.",
      ));
    }
    if name.chars().count() > 100 || num.chars().count() > 40 {
      return Err(ApiError::bad_request(
        "FIELD_TOO_LONG",
        "Job Name or Job # exceeds length limit.",
      ));
    }
    if has_illegal_control_chars(name)
      || has_illegal_control_chars(num)
      || has_illegal_control_chars(&self.installation_date)
      || has_illegal_control_chars(&self.thermofoil_ready_date)
    {
      return Err(ApiError::bad_request(
        "INVALID_CHARACTERS",
        "Job fields cannot contain control or null characters.",
      ));
    }
    if self.installation_date.chars().count() > 32
      || self.thermofoil_ready_date.chars().count() > 32
    {
      return Err(ApiError::bad_request(
        "INVALID_DATE_FIELD",
        "Date string exceeds maximum length.",
      ));
    }
    if !self.quote_price.is_finite()
      || !(0.0..=1_000_000.0).contains(&self.quote_price)
    {
      return Err(ApiError::bad_request(
        "INVALID_QUOTE_PRICE",
        "Quote price must be between $0.00 and $1,000,000.00.",
      ));
    }
    if self.pieces.is_empty() {
      return Err(ApiError::bad_request(
        "NO_PIECES",
        "At least one piece is required.",
      ));
    }
    let max_pcs = crate::security::memory::MAX_PIECES_PER_JOB;
    if self.pieces.len() > max_pcs {
      return Err(ApiError::bad_request(
        "TOO_MANY_PIECES",
        format!("Job exceeds {} piece limit.", max_pcs),
      ));
    }
    for p in &self.pieces {
      if has_illegal_control_chars(&p.zone)
        || has_illegal_control_chars(&p.overlay_type)
        || has_illegal_control_chars(&p.door_profile)
        || has_illegal_control_chars(&p.hinge_side)
        || has_illegal_control_chars(&p.interior_type)
      {
        return Err(ApiError::bad_request(
          "INVALID_CHARACTERS",
          "Millwork fields cannot contain control characters.",
        ));
      }
      if p.zone.chars().count() > 24
        || p.overlay_type.chars().count() > 24
        || p.door_profile.chars().count() > 24
        || p.hinge_side.chars().count() > 24
        || p.interior_type.chars().count() > 24
      {
        return Err(ApiError::bad_request(
          "FIELD_TOO_LONG",
          "Millwork field exceeds 24 characters.",
        ));
      }
    }
    Ok(())
  }
}

#[derive(Debug, Deserialize)]
pub struct JobStatusRequest {
  pub status: JobStatus,
}

#[derive(Debug, Deserialize)]
pub struct NoteCreateRequest {
  pub note_text: String,
}

impl NoteCreateRequest {
  pub fn validate(&self) -> Result<(), ApiError> {
    let txt = self.note_text.trim();
    if txt.is_empty() || txt.chars().count() > 500 {
      return Err(ApiError::bad_request(
        "INVALID_NOTE",
        "Note must be between 1 and 500 characters.",
      ));
    }
    if has_illegal_control_chars(txt) {
      return Err(ApiError::bad_request(
        "INVALID_CHARACTERS",
        "Note contains invalid control characters.",
      ));
    }
    Ok(())
  }
}

#[derive(Debug, Deserialize)]
pub struct TableRunRequest {
  #[serde(default)]
  pub tables: i64,
  #[serde(default)]
  pub piece_runs: HashMap<i64, i64>,
}

impl TableRunRequest {
  pub fn validate(&self) -> Result<(), ApiError> {
    if !(0..=500).contains(&self.tables) {
      return Err(ApiError::bad_request(
        "INVALID_TABLE_COUNT",
        "Tables count must be between 0 and 500.",
      ));
    }
    if self.piece_runs.is_empty() || self.piece_runs.len() > 500 {
      return Err(ApiError::bad_request(
        "INVALID_PIECE_RUNS",
        "Press run must include between 1 and 500 piece entries.",
      ));
    }
    for (&pid, &qty) in &self.piece_runs {
      if pid <= 0 || !(1..=10_000).contains(&qty) {
        return Err(ApiError::bad_request(
          "INVALID_RUN_QTY",
          "Each piece run must have a valid piece ID and quantity (1–10,000).",
        ));
      }
    }
    Ok(())
  }
}

#[derive(Debug, Deserialize)]
pub struct IncidentCreateRequest {
  pub kind: IncidentKind,
  pub reason: String,
  #[serde(default)]
  pub ccc_fault: bool,
}

impl IncidentCreateRequest {
  pub fn validate(&self) -> Result<(), ApiError> {
    let r = self.reason.trim();
    if r.is_empty() || r.chars().count() > 500 {
      return Err(ApiError::bad_request(
        "INVALID_INCIDENT_REASON",
        "Reason must be between 1 and 500 characters.",
      ));
    }
    if has_illegal_control_chars(r) {
      return Err(ApiError::bad_request(
        "INVALID_CHARACTERS",
        "Reason contains invalid control characters.",
      ));
    }
    Ok(())
  }
}

#[derive(Debug, Deserialize)]
pub struct InventoryCreateRequest {
  #[serde(default)]
  pub id: Option<i64>,
  pub name: String,
  #[serde(default = "default_cat")]
  pub category: String,
  #[serde(default)]
  pub quantity: f64,
  #[serde(default = "default_unit")]
  pub unit: String,
  #[serde(default)]
  pub min_threshold: f64,
  #[serde(default)]
  pub unit_cost: f64,
}

fn default_cat() -> String {
  "Thermofoil Rolls".into()
}
fn default_unit() -> String {
  "rolls".into()
}

impl InventoryCreateRequest {
  pub fn validate(&self) -> Result<(), ApiError> {
    let name = self.name.trim();
    let cat = self.category.trim();
    let unit = self.unit.trim();
    if name.is_empty() || name.chars().count() > 80 {
      return Err(ApiError::bad_request(
        "INVALID_ITEM_NAME",
        "Item name must be between 1 and 80 characters.",
      ));
    }
    if cat.is_empty()
      || cat.chars().count() > 64
      || unit.is_empty()
      || unit.chars().count() > 32
    {
      return Err(ApiError::bad_request(
        "INVALID_ITEM_META",
        "Category or unit exceeds length limit.",
      ));
    }
    if has_illegal_control_chars(name)
      || has_illegal_control_chars(cat)
      || has_illegal_control_chars(unit)
    {
      return Err(ApiError::bad_request(
        "INVALID_CHARACTERS",
        "Inventory fields cannot contain control characters.",
      ));
    }
    if !self.quantity.is_finite()
      || !(0.0..=1_000_000.0).contains(&self.quantity)
      || !self.min_threshold.is_finite()
      || !(0.0..=1_000_000.0).contains(&self.min_threshold)
      || !self.unit_cost.is_finite()
      || !(0.0..=100_000.0).contains(&self.unit_cost)
    {
      return Err(ApiError::bad_request(
        "INVALID_STOCK_NUMBERS",
        "Quantity, threshold, and unit cost must be valid non-negative numbers.",
      ));
    }
    Ok(())
  }
}

#[derive(Debug, Deserialize)]
pub struct AdjustStockRequest {
  pub delta: f64,
}

impl AdjustStockRequest {
  pub fn validate(&self) -> Result<(), ApiError> {
    if !self.delta.is_finite()
      || self.delta == 0.0
      || !(-100_000.0..=100_000.0).contains(&self.delta)
    {
      return Err(ApiError::bad_request(
        "INVALID_DELTA",
        "Stock adjustment delta must be a non-zero finite number within ±100,000.",
      ));
    }
    Ok(())
  }
}

#[derive(Debug, Deserialize)]
pub struct ChatPostRequest {
  pub message: String,
  #[serde(default = "default_rec")]
  pub recipient: String,
}

fn default_rec() -> String {
  "ALL".into()
}

impl ChatPostRequest {
  pub fn validate(&self) -> Result<(), ApiError> {
    let msg = self.message.trim();
    let rec = self.recipient.trim();
    if msg.is_empty()
      || msg.chars().count() > crate::security::memory::MAX_CHAT_MSG_CHARS
    {
      return Err(ApiError::bad_request(
        "INVALID_CHAT_MSG",
        "Chat message must be between 1 and 1,000 characters.",
      ));
    }
    if rec.is_empty() || rec.chars().count() > 32 {
      return Err(ApiError::bad_request(
        "INVALID_RECIPIENT",
        "Invalid chat recipient.",
      ));
    }
    if has_illegal_control_chars(msg) || has_illegal_control_chars(rec) {
      return Err(ApiError::bad_request(
        "INVALID_CHARACTERS",
        "Chat message contains invalid control characters.",
      ));
    }
    Ok(())
  }
}
