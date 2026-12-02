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
}

impl JobUpsertRequest {
  pub fn validate(&self) -> Result<(), ApiError> {
    if self.job_name.trim().is_empty() || self.job_number.trim().is_empty() {
      return Err(ApiError::bad_request(
        "MISSING_JOB_FIELDS",
        "Job Name and Job # are required.",
      ));
    }
    if self.job_name.chars().count() > 100
      || self.job_number.chars().count() > 40
    {
      return Err(ApiError::bad_request(
        "FIELD_TOO_LONG",
        "Job Name or Job # exceeds length limit.",
      ));
    }
    if self.pieces.is_empty() {
      return Err(ApiError::bad_request(
        "NO_PIECES",
        "At least one piece is required.",
      ));
    }
    if self.pieces.len() > crate::security::memory::MAX_PIECES_PER_JOB {
      return Err(ApiError::bad_request(
        "TOO_MANY_PIECES",
        "Job exceeds 250 piece limit.",
      ));
    }
    for p in &self.pieces {
      if !p.width.is_finite()
        || !p.height.is_finite()
        || p.width <= 0.0
        || p.height <= 0.0
      {
        return Err(ApiError::bad_request(
          "INVALID_DIMENSIONS",
          "Piece width and height must be positive numbers.",
        ));
      }
      if p.quantity < 1 || p.quantity > 10_000 {
        return Err(ApiError::bad_request(
          "INVALID_QUANTITY",
          "Piece quantity must be between 1 and 10,000.",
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

#[derive(Debug, Deserialize)]
pub struct TableRunRequest {
  #[serde(default)]
  pub tables: i64,
  /// Map of piece_id -> completed count recorded in this run
  pub piece_runs: HashMap<i64, i64>,
}

#[derive(Debug, Deserialize)]
pub struct IncidentCreateRequest {
  pub kind: IncidentKind,
  pub reason: String,
  #[serde(default)]
  pub ccc_fault: bool,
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

#[derive(Debug, Deserialize)]
pub struct AdjustStockRequest {
  pub delta: f64,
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
