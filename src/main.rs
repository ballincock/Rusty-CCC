#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api_types;
mod auth;
mod calc;
mod db;
mod security;
mod ui_render;
use api_types::*;

use auth::{
  generate_captcha, list_sessions, login_user, now_ms, register_user,
  revoke_sessions, validate_session, AuthState,
};
use axum::{
  extract::{ConnectInfo, Path, Query, State},
  http::{header, HeaderMap, StatusCode},
  response::{
    sse::{Event, KeepAlive, Sse},
    Html, IntoResponse, Json, Response,
  },
  routing::{delete, get, post},
  Form, Router,
};
use calc::{
  build_hinge_csv, build_inventory_csv, build_jobs_csv, compute_drawer_drills,
  enrich_piece,
};
use chrono::Local;
use db::{
  load_store, save_store, ChatMessage, InventoryItem, JobRecord, JobStatus,
  NoteRecord, PieceRecord, ThermoStore,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{
  collections::HashMap,
  convert::Infallible,
  sync::{Arc, Mutex},
  time::Duration,
};
use tao::{
  dpi::LogicalSize,
  event::{Event as TaoEvent, WindowEvent},
  event_loop::{ControlFlow, EventLoop},
  window::WindowBuilder,
};
use tokio::sync::broadcast;
use tokio_stream::{wrappers::BroadcastStream, StreamExt};
use wry::{WebContext, WebViewBuilder};

const INDEX_HTML: &str = include_str!("../index.html");
const AUTH_JS: &str = include_str!("../js/auth.js");
const APP_JS: &str = include_str!("../js/app.js");
const THREE_JS: &str = include_str!("../js/three.min.js");
const CLOSET3D_JS: &str = include_str!("../js/closet3d.js");

struct AppState {
  store: Mutex<ThermoStore>,
  auth: Mutex<AuthState>,
  reg_guard: Mutex<security::reg_sec::RegGuardState>,
  tx: broadcast::Sender<String>,
  total_visits: AtomicU64,
  total_active_secs: AtomicU64,
  store_dirty: std::sync::atomic::AtomicBool,
}

fn broadcast_event(
  tx: &broadcast::Sender<String>,
  ev_type: &str,
  alert: Option<&str>,
) {
  let payload = match alert {
    Some(msg) if !msg.is_empty() => {
      json!({ "type": ev_type, "alert": msg }).to_string()
    }
    _ => json!({ "type": ev_type }).to_string(),
  };
  let _ = tx.send(payload);
}

fn extract_token(
  headers: &HeaderMap,
  query: Option<&HashMap<String, String>>,
) -> String {
  if let Some(auth_val) = headers
    .get(header::AUTHORIZATION)
    .and_then(|v| v.to_str().ok())
  {
    if let Some(tok) = auth_val.strip_prefix("Bearer ") {
      return tok.trim().to_string();
    }
  }
  if let Some(cookie_val) =
    headers.get(header::COOKIE).and_then(|v| v.to_str().ok())
  {
    for part in cookie_val.split(';') {
      if let Some(tok) = part.trim().strip_prefix("thermo_sid=") {
        return tok.trim().to_string();
      }
    }
  }
  if let Some(q) = query {
    if let Some(tok) = q.get("token") {
      return tok.clone();
    }
  }
  String::new()
}

fn require_user(
  state: &AppState,
  headers: &HeaderMap,
  query: Option<&HashMap<String, String>>,
) -> Result<(String, String), Response> {
  let tok = extract_token(headers, query);
  match validate_session(&state.auth, &tok) {
    Some(user) => Ok((tok, user)),
    None => Err(
      (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": "Authentication required" })),
      )
        .into_response(),
    ),
  }
}

async fn serve_index(State(st): State<Arc<AppState>>) -> impl IntoResponse {
  st.total_visits.fetch_add(1, Ordering::Relaxed);
  (
    [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
    INDEX_HTML,
  )
}

async fn serve_js(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(file): Path<String>,
) -> Response {
  if file == "app.js" {
    if let Err(unauth) = require_user(&st, &headers, None) {
      return unauth;
    }
  }
  let code = match file.as_str() {
    "auth.js" => AUTH_JS,
    "app.js" => APP_JS,
    "three.min.js" => THREE_JS,
    "closet3d.js" => CLOSET3D_JS,
    _ => return StatusCode::NOT_FOUND.into_response(),
  };
  (
    [(
      header::CONTENT_TYPE,
      "application/javascript; charset=utf-8",
    )],
    code,
  )
    .into_response()
}

async fn api_captcha(State(st): State<Arc<AppState>>) -> impl IntoResponse {
  let (id, question) = generate_captcha(&st.auth);
  Json(json!({ "id": id, "question": question }))
}

async fn api_register(
  State(st): State<Arc<AppState>>,
  ConnectInfo(addr): ConnectInfo<SocketAddr>,
  headers: HeaderMap,
  Form(mut form): Form<HashMap<String, String>>,
) -> impl IntoResponse {
  if let Err(e) = security::memory::enforce_form_bounds(&form) {
    security::memory::scrub_auth_form(&mut form);
    return (StatusCode::BAD_REQUEST, Json(json!({ "error": e })))
      .into_response();
  }

  let ip_str = addr.ip().to_string();
  if let Err(e) = security::reg_sec::verify_geo_and_network(&ip_str, &headers) {
    security::memory::scrub_auth_form(&mut form);
    return (StatusCode::FORBIDDEN, Json(json!({ "error": e })))
      .into_response();
  }

  let uname_in = form.get("username").map(|s| s.trim()).unwrap_or("");
  let pass_in = form.get("password").map(|s| s.as_str()).unwrap_or("");
  let pin_in = form.get("pin").map(|s| s.trim()).unwrap_or("");
  let cid_in = form.get("captchaId").map(|s| s.as_str()).unwrap_or("");
  let cap_created = st
    .auth
    .lock()
    .unwrap()
    .captchas
    .get(cid_in)
    .map(|c| c.created_ms);

  if let Err(e) = security::reg_sec::screen_bot_and_stuffing(
    &st.reg_guard,
    &ip_str,
    uname_in,
    &headers,
    cap_created,
  )
  .and_then(|_| {
    security::reg_sec::validate_credential_hygiene(uname_in, pass_in, pin_in)
  }) {
    security::memory::scrub_auth_form(&mut form);
    return (StatusCode::BAD_REQUEST, Json(json!({ "error": e })))
      .into_response();
  }

  match security::reg_sec::check_hibp_pwned(pass_in).await {
    Ok(breaches) if breaches > 0 => {
      security::memory::scrub_auth_form(&mut form);
      return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("Passphrase appeared in {} known data breaches (HIBP). Choose a unique passphrase.", breaches) })),
            )
                .into_response();
    }
    Err(e) => {
      security::memory::scrub_auth_form(&mut form);
      return (StatusCode::BAD_GATEWAY, Json(json!({ "error": e })))
        .into_response();
    }
    Ok(_) => {}
  }

  let ua = headers
    .get(header::USER_AGENT)
    .and_then(|v| v.to_str().ok())
    .unwrap_or("Rust Desktop");
  let res = register_user(&st.store, &st.auth, &ip_str, ua, &form);
  security::memory::scrub_auth_form(&mut form);

  match res {
    Ok((tok, uname)) => {
      broadcast_event(&st.tx, "presence", None);
      let cookie = format!(
        "thermo_sid={}; HttpOnly; SameSite=Strict; Path=/; Max-Age=43200",
        tok
      );
      (
        StatusCode::CREATED,
        [(header::SET_COOKIE, cookie)],
        Json(json!({ "token": tok, "username": uname })),
      )
        .into_response()
    }
    Err(e) => {
      (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response()
    }
  }
}

async fn api_login(
  State(st): State<Arc<AppState>>,
  ConnectInfo(addr): ConnectInfo<SocketAddr>,
  headers: HeaderMap,
  Form(mut form): Form<HashMap<String, String>>,
) -> impl IntoResponse {
  if let Err(e) = security::memory::enforce_form_bounds(&form) {
    security::memory::scrub_auth_form(&mut form);
    return (StatusCode::BAD_REQUEST, Json(json!({ "error": e })))
      .into_response();
  }
  let ua = headers
    .get(header::USER_AGENT)
    .and_then(|v| v.to_str().ok())
    .unwrap_or("Rust Desktop");
  let res = login_user(&st.store, &st.auth, &addr.ip().to_string(), ua, &form);
  security::memory::scrub_auth_form(&mut form);
  match res {
    Ok((tok, uname)) => {
      broadcast_event(&st.tx, "presence", None);
      let cookie = format!(
        "thermo_sid={}; HttpOnly; SameSite=Strict; Path=/; Max-Age=43200",
        tok
      );
      (
        StatusCode::OK,
        [(header::SET_COOKIE, cookie)],
        Json(json!({ "token": tok, "username": uname })),
      )
        .into_response()
    }
    Err(e) => {
      (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response()
    }
  }
}

async fn api_sse(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Query(q): Query<HashMap<String, String>>,
) -> Result<
  Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>>,
  Response,
> {
  let _ = require_user(&st, &headers, Some(&q))?;
  let rx = st.tx.subscribe();
  let stream = BroadcastStream::new(rx).filter_map(|res| match res {
    Ok(msg) => Some(Ok(Event::default().data(msg))),
    Err(_) => None,
  });
  Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}
async fn api_me(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> impl IntoResponse {
  match require_user(&st, &headers, None) {
    Ok((_, user)) => Json(json!({ "username": user })).into_response(),
    Err(r) => r,
  }
}

async fn api_logout(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> impl IntoResponse {
  let mut tok = extract_token(&headers, None);
  {
    let mut auth = st.auth.lock().unwrap();
    if let Some(mut removed) = auth.sessions.remove(&tok) {
      security::memory::scrub_secret_string(&mut removed.token);
    }
    auth::save_sessions(&auth);
  }
  security::memory::scrub_secret_string(&mut tok);
  broadcast_event(&st.tx, "presence", None);
  (
    [(
      header::SET_COOKIE,
      "thermo_sid=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0",
    )],
    Json(json!({ "ok": true })),
  )
}

async fn api_sessions(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> impl IntoResponse {
  let (tok, _) = match require_user(&st, &headers, None) {
    Ok(v) => v,
    Err(r) => return r,
  };
  Json(list_sessions(&st.auth, &tok)).into_response()
}

async fn api_revoke(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Form(f): Form<HashMap<String, String>>,
) -> impl IntoResponse {
  let (tok, _) = match require_user(&st, &headers, None) {
    Ok(v) => v,
    Err(r) => return r,
  };
  let id = f.get("id").map(|s| s.as_str()).unwrap_or("");
  let all = f.get("allOthers").map(|s| s == "1").unwrap_or(false);
  revoke_sessions(&st.auth, &tok, id, all);
  broadcast_event(&st.tx, "presence", None);
  Json(json!({ "ok": true })).into_response()
}

async fn api_alerts(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Form(f): Form<HashMap<String, String>>,
) -> impl IntoResponse {
  let (_, actor) = match require_user(&st, &headers, None) {
    Ok(v) => v,
    Err(r) => return r,
  };
  if let Some(msg) = f.get("message").filter(|m| !m.trim().is_empty()) {
    broadcast_event(
      &st.tx,
      "alert",
      Some(&format!("{} {}", actor, msg.trim())),
    );
  }
  Json(json!({ "ok": true })).into_response()
}

async fn api_jobs_list(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> impl IntoResponse {
  let _ = match require_user(&st, &headers, None) {
    Ok(v) => v,
    Err(r) => return r,
  };
  Json(st.store.lock().unwrap().jobs.clone()).into_response()
}

async fn api_job_detail(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(id): Path<i64>,
) -> Result<impl IntoResponse, ApiError> {
  if require_user(&st, &headers, None).is_err() {
    return Err(ApiError {
      status: StatusCode::UNAUTHORIZED,
      code: "UNAUTH",
      message: "Authentication required".into(),
    });
  }
  let store = st.store.lock().unwrap();
  let j = store
    .jobs
    .iter()
    .find(|j| j.id == id)
    .ok_or_else(|| ApiError::not_found("JOB_NOT_FOUND", "Job not found."))?;

  let mut material_cost = 0.0;
  let mut tables_pressed = 0i64;
  let mut sq_ft_pressed = 0.0;

  for r in store.run_logs.iter().filter(|r| r.job_id == id) {
    material_cost += r.material_cost;
    tables_pressed += r.tables_count;
    sq_ft_pressed += r.sq_ft;
  }

  let est = calc::estimate_job_material_cost(j, &store.inventory);
  let active_cost = if material_cost > 0.0 {
    material_cost
  } else {
    est.est_total_cost
  };
  let rework_count = store.incidents.iter().filter(|i| i.job_id == id).count();
  let net_profit = j.quote_price - active_cost;
  let margin_pct = if j.quote_price > 0.0 {
    ((net_profit / j.quote_price) * 1000.0).round() / 10.0
  } else {
    0.0
  };

  Ok(Json(json!({
      "id": j.id,
      "job_name": j.job_name,
      "job_number": j.job_number,
      "creation_date": j.creation_date,
      "installation_date": j.installation_date,
      "thermofoil_ready_date": j.thermofoil_ready_date,
      "paintable_mdf": j.paintable_mdf,
      "color_verified": j.color_verified,
      "quote_price": j.quote_price,
      "status": j.status,
      "pieces": j.pieces,
      "notes": j.notes,
      "cost_summary": {
          "est_total_cost": est.est_total_cost,
          "est_mdf_sheets": est.est_mdf_sheets,
          "est_tables": est.est_tables,
          "est_thermofoil_yards": est.est_thermofoil_yards,
          "material_cost": (material_cost * 100.0).round() / 100.0,
          "tables_pressed": tables_pressed,
          "sq_ft_pressed": (sq_ft_pressed * 100.0).round() / 100.0,
          "rework_incidents": rework_count,
          "net_profit": (net_profit * 100.0).round() / 100.0,
          "margin_pct": margin_pct
      }
  })))
}

async fn ui_job_detail(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(id): Path<i64>,
) -> impl IntoResponse {
  if require_user(&st, &headers, None).is_err() {
    return (StatusCode::UNAUTHORIZED, Html("Unauthorized".to_string()))
      .into_response();
  }
  let store = st.store.lock().unwrap();
  let Some(j) = store.jobs.iter().find(|x| x.id == id) else {
    return (StatusCode::NOT_FOUND, Html("Job not found".to_string()))
      .into_response();
  };

  let est = calc::estimate_job_material_cost(j, &store.inventory);
  let mut tables_pressed: i64 = 0;
  let mut sq_ft_pressed: f64 = 0.0;
  let mut material_cost: f64 = 0.0;
  for l in &store.run_logs {
    if l.job_id == id {
      tables_pressed += l.tables_count;
      sq_ft_pressed += l.sq_ft;
      material_cost += l.material_cost;
    }
  }
  let net_profit = if j.quote_price > 0.0 {
    j.quote_price - material_cost
  } else {
    0.0
  };
  let margin_pct = if j.quote_price > 0.0 {
    ((net_profit / j.quote_price) * 1000.0).round() / 10.0
  } else {
    0.0
  };

  let cs = ui_render::JobCostView {
    est_total_cost: est.est_total_cost,
    est_mdf_sheets: est.est_mdf_sheets,
    est_thermofoil_yards: est.est_thermofoil_yards,
    material_cost: (material_cost * 100.0).round() / 100.0,
    tables_pressed,
    sq_ft_pressed: (sq_ft_pressed * 100.0).round() / 100.0,
    net_profit: (net_profit * 100.0).round() / 100.0,
    margin_pct,
  };
  Html(ui_render::render_job_detail_html(j, &cs)).into_response()
}

async fn api_job_support_pieces(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(id): Path<i64>,
) -> impl IntoResponse {
  let _ = match require_user(&st, &headers, None) {
    Ok(v) => v,
    Err(r) => return r,
  };
  let store = st.store.lock().unwrap();
  match store.jobs.iter().find(|j| j.id == id) {
    Some(j) => {
      let computed: Vec<_> = j
        .pieces
        .iter()
        .filter(|p| {
          let color_low = p.color.to_ascii_lowercase();
          p.completed_qty < p.quantity
            && !color_low.contains("paint")
            && !color_low.contains("raw mdf")
        })
        .map(enrich_piece)
        .collect();
      Json(computed).into_response()
    }
    None => (
      StatusCode::NOT_FOUND,
      Json(json!({ "error": "Job not found" })),
    )
      .into_response(),
  }
}

async fn api_job_drills(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(id): Path<i64>,
  Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
  let _ = match require_user(&st, &headers, None) {
    Ok(v) => v,
    Err(r) => return r,
  };
  let mm: f64 = q
    .get("mm")
    .and_then(|v| v.parse::<f64>().ok())
    .unwrap_or(128.0)
    .max(1.0);
  let store = st.store.lock().unwrap();
  match store.jobs.iter().find(|j| j.id == id) {
    Some(j) => Json(compute_drawer_drills(j, mm)).into_response(),
    None => (
      StatusCode::NOT_FOUND,
      Json(json!({ "error": "Job not found" })),
    )
      .into_response(),
  }
}

async fn api_job_create(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Json(req): Json<JobUpsertRequest>,
) -> Result<impl IntoResponse, ApiError> {
  let (_, actor) = require_user(&st, &headers, None).map_err(|_| ApiError {
    status: StatusCode::UNAUTHORIZED,
    code: "UNAUTH",
    message: "Authentication required".into(),
  })?;
  req.validate()?;

  let job_num_clean = req.job_number.trim().to_string();
  let job_name_clean = req.job_name.trim().to_string();

  let new_id = {
    let mut store = st.store.lock().unwrap();
    security::rbac::require_permission(
      &store,
      &actor,
      security::rbac::Permission::OperateFloor,
    )?;

    if store.jobs.len() >= security::memory::MAX_JOBS {
      return Err(ApiError::bad_request(
        "JOB_ARCHIVE_FULL",
        "Active/completed job archive limit (500) reached.",
      ));
    }

    let jid = store.alloc_id();
    let mut pieces = Vec::with_capacity(req.pieces.len());
    let mut has_paintable = false;

    for p in &req.pieces {
      let pid = store.alloc_id();
      let color_trim = p.color.trim().to_string();
      if color_trim.to_ascii_lowercase().contains("paint") {
        has_paintable = true;
      }
      let part_trim = p.part_type.trim().to_string();
      let is_drawer = part_trim.eq_ignore_ascii_case("Drawer");
      let is_hamper = part_trim.eq_ignore_ascii_case("Hamper");
      pieces.push(PieceRecord {
        id: pid,
        width: security::memory::sanitize_dimension(p.width, 0.5, 240.0),
        height: security::memory::sanitize_dimension(p.height, 0.5, 240.0),
        quantity: security::memory::sanitize_qty(p.quantity, 1, 10_000),
        completed_qty: 0,
        color: color_trim,
        is_drawer,
        is_hamper,
        part_type: part_trim,
        wood_grain: p.lock_grain,
        vertical_grain: p.lock_grain && p.vertical_grain,
        is_slab: if is_drawer { false } else { p.is_slab },
        handle_position: p.handle_position.trim().to_string(),
        lock_grain: p.lock_grain,
        bay_index: p.bay_index.clamp(0, 24),
        wall_index: p.wall_index.clamp(0, 3),
        zone: p.zone.trim().to_string(),
        overlay_type: p.overlay_type.trim().to_string(),
        door_profile: p.door_profile.trim().to_string(),
        hinge_side: p.hinge_side.trim().to_string(),
        interior_type: p.interior_type.trim().to_string(),
        elevation_aff_in: security::memory::sanitize_dimension(
          p.elevation_aff_in,
          0.0,
          144.0,
        ),
      });
    }

    store.jobs.push(JobRecord {
      id: jid,
      job_name: job_name_clean.clone(),
      job_number: job_num_clean.clone(),
      creation_date: Local::now().format("%Y-%m-%d").to_string(),
      installation_date: req.installation_date.trim().to_string(),
      thermofoil_ready_date: req.thermofoil_ready_date.trim().to_string(),
      paintable_mdf: has_paintable,
      color_verified: req.color_verified,
      quote_price: security::memory::sanitize_dimension(
        req.quote_price,
        0.0,
        1_000_000.0,
      ),
      status: JobStatus::Active,
      pieces,
      notes: Vec::new(),
      room_width_in: security::memory::sanitize_dimension(
        req.room_width_in,
        0.0,
        600.0,
      ),
      room_depth_in: security::memory::sanitize_dimension(
        req.room_depth_in,
        0.0,
        600.0,
      ),
      ceiling_height_in: security::memory::sanitize_dimension(
        req.ceiling_height_in,
        0.0,
        240.0,
      ),
    });
    save_store(&mut store);
    jid
  };

  security::audit::append_audit_event(
    db::SQLITE_DB_FILE,
    now_ms(),
    &actor,
    "JOB_CREATED",
    &format!("Job #{} (id={})", job_num_clean, new_id),
    &format!(
      "Created '{}' with {} piece lines",
      job_name_clean,
      req.pieces.len()
    ),
  );
  broadcast_event(
    &st.tx,
    "jobs",
    Some(&format!("{} created Job #{}.", actor, job_num_clean)),
  );
  Ok((StatusCode::CREATED, Json(json!({ "id": new_id }))))
}

async fn api_job_update(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(id): Path<i64>,
  Json(req): Json<JobUpsertRequest>,
) -> Result<impl IntoResponse, ApiError> {
  let (_, actor) = require_user(&st, &headers, None).map_err(|_| ApiError {
    status: StatusCode::UNAUTHORIZED,
    code: "UNAUTH",
    message: "Authentication required".into(),
  })?;
  req.validate()?;

  let job_num_clean = req.job_number.trim().to_string();
  let job_name_clean = req.job_name.trim().to_string();

  {
    let mut store = st.store.lock().unwrap();
    security::rbac::require_permission(
      &store,
      &actor,
      security::rbac::Permission::OperateFloor,
    )?;

    let mut new_pieces = Vec::with_capacity(req.pieces.len());
    let mut has_paintable = false;

    for p in &req.pieces {
      let pid = store.alloc_id();
      let color_trim = p.color.trim().to_string();
      if color_trim.to_ascii_lowercase().contains("paint") {
        has_paintable = true;
      }
      let part_trim = p.part_type.trim().to_string();
      let is_drawer = part_trim.eq_ignore_ascii_case("Drawer");
      let is_hamper = part_trim.eq_ignore_ascii_case("Hamper");
      new_pieces.push(PieceRecord {
        id: pid,
        width: security::memory::sanitize_dimension(p.width, 0.5, 240.0),
        height: security::memory::sanitize_dimension(p.height, 0.5, 240.0),
        quantity: security::memory::sanitize_qty(p.quantity, 1, 10_000),
        completed_qty: 0,
        color: color_trim,
        is_drawer,
        is_hamper,
        part_type: part_trim,
        wood_grain: p.lock_grain,
        vertical_grain: p.lock_grain && p.vertical_grain,
        is_slab: if is_drawer { false } else { p.is_slab },
        handle_position: p.handle_position.trim().to_string(),
        lock_grain: p.lock_grain,
        bay_index: p.bay_index.clamp(0, 24),
        wall_index: p.wall_index.clamp(0, 3),
        zone: p.zone.trim().to_string(),
        overlay_type: p.overlay_type.trim().to_string(),
        door_profile: p.door_profile.trim().to_string(),
        hinge_side: p.hinge_side.trim().to_string(),
        interior_type: p.interior_type.trim().to_string(),
        elevation_aff_in: security::memory::sanitize_dimension(
          p.elevation_aff_in,
          0.0,
          144.0,
        ),
      });
    }

    let j =
      store.jobs.iter_mut().find(|j| j.id == id).ok_or_else(|| {
        ApiError::not_found("JOB_NOT_FOUND", "Job not found.")
      })?;
    j.job_name = job_name_clean.clone();
    j.job_number = job_num_clean.clone();
    j.installation_date = req.installation_date.trim().to_string();
    j.thermofoil_ready_date = req.thermofoil_ready_date.trim().to_string();
    j.color_verified = req.color_verified;
    j.quote_price =
      security::memory::sanitize_dimension(req.quote_price, 0.0, 1_000_000.0);
    j.pieces = new_pieces;
    j.paintable_mdf = has_paintable;
    j.room_width_in =
      security::memory::sanitize_dimension(req.room_width_in, 0.0, 600.0);
    j.room_depth_in =
      security::memory::sanitize_dimension(req.room_depth_in, 0.0, 600.0);
    j.ceiling_height_in =
      security::memory::sanitize_dimension(req.ceiling_height_in, 0.0, 240.0);

    save_store(&mut store);
  }

  security::audit::append_audit_event(
    db::SQLITE_DB_FILE,
    now_ms(),
    &actor,
    "JOB_UPDATED",
    &format!("Job #{} (id={})", job_num_clean, id),
    &format!(
      "Updated '{}' ({} piece lines)",
      job_name_clean,
      req.pieces.len()
    ),
  );
  broadcast_event(
    &st.tx,
    "jobs",
    Some(&format!("{} updated Job #{}.", actor, job_num_clean)),
  );
  Ok(Json(json!({ "ok": true })))
}

async fn api_job_status(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(id): Path<i64>,
  Json(req): Json<JobStatusRequest>,
) -> Result<impl IntoResponse, ApiError> {
  let (_, actor) = require_user(&st, &headers, None).map_err(|_| ApiError {
    status: StatusCode::UNAUTHORIZED,
    code: "UNAUTH",
    message: "Authentication required".into(),
  })?;
  {
    let mut store = st.store.lock().unwrap();
    let j =
      store.jobs.iter_mut().find(|j| j.id == id).ok_or_else(|| {
        ApiError::not_found("JOB_NOT_FOUND", "Job not found.")
      })?;
    j.status = req.status;
    save_store(&mut store);
  }
  broadcast_event(
    &st.tx,
    "jobs",
    Some(&format!("{} updated Job #{} status.", actor, id)),
  );
  Ok(Json(json!({ "ok": true })))
}

async fn api_job_notes(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(id): Path<i64>,
  Json(req): Json<NoteCreateRequest>,
) -> Result<impl IntoResponse, ApiError> {
  let (_, actor) = require_user(&st, &headers, None).map_err(|_| ApiError {
    status: StatusCode::UNAUTHORIZED,
    code: "UNAUTH",
    message: "Authentication required".into(),
  })?;
  req.validate()?;
  let txt = req.note_text.trim().to_string();

  let jnum = {
    let mut store = st.store.lock().unwrap();
    security::rbac::require_permission(
      &store,
      &actor,
      security::rbac::Permission::OperateFloor,
    )?;

    let nid = store.alloc_id();
    let j =
      store.jobs.iter_mut().find(|j| j.id == id).ok_or_else(|| {
        ApiError::not_found("JOB_NOT_FOUND", "Job not found.")
      })?;
    let jnum = j.job_number.clone();
    j.notes.push(NoteRecord {
      id: nid,
      note_text: txt,
      created_at: Local::now().format("%Y-%m-%d").to_string(),
      author: actor.clone(),
    });
    save_store(&mut store);
    jnum
  };

  broadcast_event(
    &st.tx,
    "jobs",
    Some(&format!("{} added note to Job #{}.", actor, jnum)),
  );
  Ok((StatusCode::CREATED, Json(json!({ "ok": true }))))
}

async fn api_job_runs(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(id): Path<i64>,
  Json(req): Json<TableRunRequest>,
) -> Result<impl IntoResponse, ApiError> {
  let (_, actor) = require_user(&st, &headers, None).map_err(|_| ApiError {
    status: StatusCode::UNAUTHORIZED,
    code: "UNAUTH",
    message: "Authentication required".into(),
  })?;
  req.validate()?;
  let tables_add = req.tables.max(0);
  let today = Local::now().format("%Y-%m-%d").to_string();

  let (summary, jnum) = {
    let mut store = st.store.lock().unwrap();
    security::rbac::require_permission(
      &store,
      &actor,
      security::rbac::Permission::OperateFloor,
    )?;

    let now = now_ms();
    let mut pending_runs: Vec<(String, i64, f64)> = Vec::new();
    let mut color_sqft: std::collections::BTreeMap<String, f64> =
      std::collections::BTreeMap::new();

    let jnum = {
      let j = store.jobs.iter_mut().find(|j| j.id == id).ok_or_else(|| {
        ApiError::not_found("JOB_NOT_FOUND", "Job not found.")
      })?;
      let jnum = j.job_number.clone();

      for p in &mut j.pieces {
        if let Some(&add) = req.piece_runs.get(&p.id) {
          let actual_add = add.max(0).min(p.remaining_qty());
          if actual_add > 0 {
            p.completed_qty += actual_add;
            let sq_ft = p.area_sqft() * (actual_add as f64);
            *color_sqft.entry(p.color.trim().to_string()).or_insert(0.0) +=
              sq_ft;
            pending_runs.push((p.color.clone(), actual_add, sq_ft));
          }
        }
      }
      jnum
    };

    let mut logged_entries = Vec::with_capacity(pending_runs.len());
    for (color, pieces_count, sq_ft) in pending_runs {
      let run_id = store.alloc_id();
      logged_entries.push(db::RunLogEntry {
        id: run_id,
        job_id: id,
        job_number: jnum.clone(),
        color,
        pieces_count,
        sq_ft,
        tables_count: 0,
        timestamp_ms: now,
        operator: actor.clone(),
        material_cost: 0.0,
      });
    }

    let summary = calc::deduct_run_materials(
      &mut store.inventory,
      &color_sqft,
      tables_add,
      &today,
    );
    let ts_label = Local::now().format("%Y-%m-%d %I:%M %p").to_string();
    for alert_msg in &summary.low_stock_alerts {
      let aid = store.alloc_id();
      store.alerts.push(db::ShopAlert {
        id: aid,
        item_id: 0,
        item_name: jnum.clone(),
        message: alert_msg.clone(),
        created_at: ts_label.clone(),
        acknowledged: false,
      });
    }

    if let Some(first) = logged_entries.first_mut() {
      first.tables_count = tables_add;
      first.material_cost = summary.total_cost_usd;
    }
    store.run_logs.extend(logged_entries);
    save_store(&mut store);
    (summary, jnum)
  };

  security::audit::append_audit_event(
    db::SQLITE_DB_FILE,
    now_ms(),
    &actor,
    "TABLE_RUN",
    &format!("Job #{} (id={})", jnum, id),
    &format!(
      "Tables: {}, MDF: {} sheets, Foil: {} yds, Cost: ${:.2}",
      tables_add,
      summary.mdf_sheets_used,
      summary.thermofoil_yards_used,
      summary.total_cost_usd
    ),
  );
  broadcast_event(
    &st.tx,
    "jobs",
    Some(&format!("{} recorded table run on Job #{}.", actor, jnum)),
  );
  broadcast_event(&st.tx, "inventory", None);
  for alert in &summary.low_stock_alerts {
    broadcast_event(&st.tx, "alert", Some(alert));
  }
  Ok(Json(json!({
      "ok": true,
      "mdf_sheets_used": summary.mdf_sheets_used,
      "thermofoil_yards_used": summary.thermofoil_yards_used,
      "total_cost_usd": summary.total_cost_usd,
      "low_stock_alerts": summary.low_stock_alerts
  })))
}

async fn api_job_delete(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(id): Path<i64>,
) -> Result<impl IntoResponse, ApiError> {
  let (_, actor) = require_user(&st, &headers, None).map_err(|_| ApiError {
    status: StatusCode::UNAUTHORIZED,
    code: "UNAUTH",
    message: "Authentication required".into(),
  })?;
  let deleted_num = {
    let mut store = st.store.lock().unwrap();
    security::rbac::require_permission(
      &store,
      &actor,
      security::rbac::Permission::DeleteRecords,
    )?;
    let jnum = store
      .jobs
      .iter()
      .find(|j| j.id == id)
      .map(|j| j.job_number.clone())
      .ok_or_else(|| ApiError::not_found("JOB_NOT_FOUND", "Job not found."))?;
    store.jobs.retain(|j| j.id != id);
    save_store(&mut store);
    jnum
  };
  security::audit::append_audit_event(
    db::SQLITE_DB_FILE,
    now_ms(),
    &actor,
    "JOB_DELETED",
    &format!("Job #{} (id={})", deleted_num, id),
    "Deleted job record from SQLite WAL store",
  );
  broadcast_event(
    &st.tx,
    "jobs",
    Some(&format!("{} deleted Job #{}.", actor, deleted_num)),
  );
  Ok(Json(json!({ "ok": true })))
}

async fn api_inv_list(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
  if require_user(&st, &headers, None).is_err() {
    return Err(ApiError {
      status: StatusCode::UNAUTHORIZED,
      code: "UNAUTH",
      message: "Authentication required".into(),
    });
  }
  let store = st.store.lock().unwrap();
  Ok(Json(store.inventory.clone()))
}

async fn api_inv_create(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Json(req): Json<InventoryCreateRequest>,
) -> Result<impl IntoResponse, ApiError> {
  let (_, actor) = require_user(&st, &headers, None).map_err(|_| ApiError {
    status: StatusCode::UNAUTHORIZED,
    code: "UNAUTH",
    message: "Authentication required".into(),
  })?;
  req.validate()?;

  let name = req.name.trim().to_string();
  let cat = req.category.trim().to_string();
  let unit = req.unit.trim().to_string();
  let today = Local::now().format("%Y-%m-%d").to_string();
  let qty =
    security::memory::sanitize_dimension(req.quantity, 0.0, 1_000_000.0);
  let min_t =
    security::memory::sanitize_dimension(req.min_threshold, 0.0, 1_000_000.0);
  let cost =
    security::memory::sanitize_dimension(req.unit_cost, 0.0, 100_000.0);

  let (action_label, target_label, status_code) = {
    let mut store = st.store.lock().unwrap();
    security::rbac::require_permission(
      &store,
      &actor,
      security::rbac::Permission::OperateFloor,
    )?;

    if let Some(eid) = req.id.filter(|&v| v > 0) {
      let it = store
        .inventory
        .iter_mut()
        .find(|i| i.id == eid)
        .ok_or_else(|| {
          ApiError::not_found("ITEM_NOT_FOUND", "Inventory item not found.")
        })?;
      it.name = name.clone();
      it.category = cat.clone();
      it.quantity = qty;
      it.unit = unit.clone();
      it.min_threshold = min_t;
      it.unit_cost = cost;
      it.updated_at = today;
      save_store(&mut store);
      (
        "INVENTORY_UPDATED",
        format!("{} (id={})", name, eid),
        StatusCode::OK,
      )
    } else {
      if store.inventory.len() >= security::memory::MAX_INVENTORY_ITEMS {
        return Err(ApiError::bad_request(
          "INVENTORY_FULL",
          "Inventory item limit (1,000) reached.",
        ));
      }
      let nid = store.alloc_id();
      store.inventory.push(InventoryItem {
        id: nid,
        name: name.clone(),
        category: cat.clone(),
        quantity: qty,
        initial_quantity: qty,
        unit: unit.clone(),
        min_threshold: min_t,
        unit_cost: cost,
        notes: String::new(),
        updated_at: today,
      });
      save_store(&mut store);
      (
        "INVENTORY_CREATED",
        format!("{} (id={})", name, nid),
        StatusCode::CREATED,
      )
    }
  };

  security::audit::append_audit_event(
    db::SQLITE_DB_FILE,
    now_ms(),
    &actor,
    action_label,
    &target_label,
    &format!("{} {} @ ${:.2}/{}", qty, unit, cost, unit),
  );
  broadcast_event(
    &st.tx,
    "inventory",
    Some(&format!("{} updated inventory ({}).", actor, name)),
  );
  Ok((status_code, Json(json!({ "ok": true }))))
}

async fn api_inv_adjust(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(id): Path<i64>,
  Json(req): Json<AdjustStockRequest>,
) -> Result<impl IntoResponse, ApiError> {
  let (_, actor) = require_user(&st, &headers, None).map_err(|_| ApiError {
    status: StatusCode::UNAUTHORIZED,
    code: "UNAUTH",
    message: "Authentication required".into(),
  })?;
  req.validate()?;
  if !req.delta.is_finite() {
    return Err(ApiError::bad_request(
      "INVALID_DELTA",
      "Invalid stock adjustment value.",
    ));
  }
  {
    let mut store = st.store.lock().unwrap();
    let it =
      store
        .inventory
        .iter_mut()
        .find(|i| i.id == id)
        .ok_or_else(|| {
          ApiError::not_found("INV_NOT_FOUND", "Inventory item not found.")
        })?;
    it.quantity = security::memory::sanitize_dimension(
      it.quantity + req.delta,
      0.0,
      1_000_000.0,
    );
    it.updated_at = Local::now().format("%Y-%m-%d").to_string();
    save_store(&mut store);
  }
  security::audit::append_audit_event(
    db::SQLITE_DB_FILE,
    now_ms(),
    &actor,
    "INV_ADJUSTED",
    &format!("Item id={}", id),
    &format!("Adjusted stock delta by {:+.2}", req.delta),
  );
  broadcast_event(
    &st.tx,
    "inventory",
    Some(&format!("{} adjusted stock on Item #{}.", actor, id)),
  );
  Ok(Json(json!({ "ok": true })))
}

async fn api_inv_delete(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(id): Path<i64>,
) -> Result<impl IntoResponse, ApiError> {
  let (_, actor) = require_user(&st, &headers, None).map_err(|_| ApiError {
    status: StatusCode::UNAUTHORIZED,
    code: "UNAUTH",
    message: "Authentication required".into(),
  })?;
  let deleted_name = {
    let mut store = st.store.lock().unwrap();
    security::rbac::require_permission(
      &store,
      &actor,
      security::rbac::Permission::DeleteRecords,
    )?;
    let item_name = store
      .inventory
      .iter()
      .find(|i| i.id == id)
      .map(|i| i.name.clone())
      .ok_or_else(|| {
        ApiError::not_found("INV_NOT_FOUND", "Inventory item not found.")
      })?;
    store.inventory.retain(|i| i.id != id);
    save_store(&mut store);
    item_name
  };
  security::audit::append_audit_event(
    db::SQLITE_DB_FILE,
    now_ms(),
    &actor,
    "INV_DELETED",
    &format!("{} (id={})", deleted_name, id),
    "Deleted inventory SKU from SQLite WAL store",
  );
  broadcast_event(
    &st.tx,
    "inventory",
    Some(&format!(
      "{} deleted inventory item {}.",
      actor, deleted_name
    )),
  );
  Ok(Json(json!({ "ok": true })))
}

async fn api_table_get(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> impl IntoResponse {
  let _ = match require_user(&st, &headers, None) {
    Ok(v) => v,
    Err(r) => return r,
  };
  let raw = st.store.lock().unwrap().live_table_json.clone();
  (
    [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
    raw,
  )
    .into_response()
}

#[derive(serde::Serialize, serde::Deserialize)]
struct TableStatePayload {
  #[serde(default)]
  tables: Vec<calc::NestedBedDto>,
  #[serde(default, rename = "lockedColor")]
  locked_color: Option<String>,
}

async fn api_table_post(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  body: String,
) -> impl IntoResponse {
  let Ok((_, actor)) = require_user(&st, &headers, None) else {
    return StatusCode::UNAUTHORIZED.into_response();
  };
  if body.len() > security::memory::MAX_TABLE_STATE_BYTES {
    return StatusCode::PAYLOAD_TOO_LARGE.into_response();
  }
  let Ok(parsed) = serde_json::from_str::<TableStatePayload>(&body) else {
    return StatusCode::BAD_REQUEST.into_response();
  };
  if parsed.tables.len() > 50
    || parsed.tables.iter().any(|b| b.placed.len() > 250)
  {
    return StatusCode::BAD_REQUEST.into_response();
  }
  let Ok(canonical) = serde_json::to_string(&parsed) else {
    return StatusCode::BAD_REQUEST.into_response();
  };

  {
    let mut store = st.store.lock().unwrap();
    if let Err(err) = security::rbac::require_permission(
      &store,
      &actor,
      security::rbac::Permission::OperateFloor,
    ) {
      return err.into_response();
    }
    store.live_table_json = canonical;
  }
  st.store_dirty.store(true, Ordering::Release);
  broadcast_event(&st.tx, "table", None);
  Json(json!({ "ok": true })).into_response()
}

async fn api_export_jobs(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
  let (_, actor) = match require_user(&st, &headers, None) {
    Ok(v) => v,
    Err(r) => return r,
  };
  if security::rbac::require_permission(
    &st.store.lock().unwrap(),
    &actor,
    security::rbac::Permission::ExportFullCsv,
  )
  .is_err()
  {
    return (
      StatusCode::FORBIDDEN,
      Json(json!({ "error": "Insufficient role to export CSV." })),
    )
      .into_response();
  }
  let tab = q.get("status").map(|s| s.as_str()).unwrap_or("active");
  let raw_csv = build_jobs_csv(&st.store.lock().unwrap().jobs, tab);
  let csv = match security::memory::finalize_csv_buffer(raw_csv) {
    Ok(c) => c,
    Err(e) => {
      return (StatusCode::PAYLOAD_TOO_LARGE, Json(json!({ "error": e })))
        .into_response()
    }
  };
  broadcast_event(
    &st.tx,
    "alert",
    Some(&format!("{} exported Jobs CSV ({}).", actor, tab)),
  );
  (
    [
      (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
      (
        header::CONTENT_DISPOSITION,
        format!("attachment; filename=\"thermo_jobs_{}.csv\"", tab),
      ),
    ],
    csv,
  )
    .into_response()
}

async fn api_export_inventory(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> impl IntoResponse {
  let (_, actor) = match require_user(&st, &headers, None) {
    Ok(v) => v,
    Err(r) => return r,
  };
  let raw_csv = build_inventory_csv(&st.store.lock().unwrap().inventory);
  let csv = match security::memory::finalize_csv_buffer(raw_csv) {
    Ok(c) => c,
    Err(e) => {
      return (StatusCode::PAYLOAD_TOO_LARGE, Json(json!({ "error": e })))
        .into_response()
    }
  };
  broadcast_event(
    &st.tx,
    "alert",
    Some(&format!("{} exported Shop Inventory CSV.", actor)),
  );
  (
    [
      (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
      (
        header::CONTENT_DISPOSITION,
        "attachment; filename=\"thermo_shop_inventory.csv\"",
      ),
    ],
    csv,
  )
    .into_response()
}

async fn api_export_hinge(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(id): Path<i64>,
  Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
  let (_, actor) = match require_user(&st, &headers, None) {
    Ok(v) => v,
    Err(r) => return r,
  };
  let mm: f64 = q
    .get("mm")
    .and_then(|v| v.parse::<f64>().ok())
    .unwrap_or(128.0);
  let store = st.store.lock().unwrap();
  match store.jobs.iter().find(|j| j.id == id) {
    Some(j) => {
      let csv =
        match security::memory::finalize_csv_buffer(build_hinge_csv(j, mm)) {
          Ok(c) => c,
          Err(e) => {
            return (StatusCode::PAYLOAD_TOO_LARGE, Json(json!({ "error": e })))
              .into_response()
          }
        };
      let fname = format!("drawer_drills_{}.csv", j.job_number);
      broadcast_event(
        &st.tx,
        "alert",
        Some(&format!("{} exported Drawer Drills CSV.", actor)),
      );
      (
        [
          (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
          (
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", fname),
          ),
        ],
        csv,
      )
        .into_response()
    }
    None => (
      StatusCode::NOT_FOUND,
      Json(json!({ "error": "Job not found" })),
    )
      .into_response(),
  }
}

#[derive(Serialize)]
struct ChatMsgView {
  id: i64,
  username: String,
  recipient: String,
  message: String,
  created_at: String,
  #[serde(rename = "readByMe")]
  read_by_me: bool,
  seen: bool,
}

async fn api_chat_get(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> impl IntoResponse {
  let (_, me) = match require_user(&st, &headers, None) {
    Ok(v) => v,
    Err(r) => return r,
  };
  let now = now_ms();
  let online_users: Vec<String> = st
    .auth
    .lock()
    .unwrap()
    .sessions
    .values()
    .filter(|s| now <= s.expires_ms)
    .map(|s| s.username.clone())
    .collect();
  let store = st.store.lock().unwrap();
  let users: Vec<Value> = store
    .users
    .iter()
    .map(|u| {
      let on = online_users
        .iter()
        .any(|o| o.eq_ignore_ascii_case(&u.username));
      json!({ "username": u.username, "online": on })
    })
    .collect();
  let msgs: Vec<ChatMsgView> = store
    .chat
    .iter()
    .filter(|m| {
      m.recipient == "ALL"
        || m.recipient.eq_ignore_ascii_case(&me)
        || m.username.eq_ignore_ascii_case(&me)
    })
    .map(|m| ChatMsgView {
      id: m.id,
      username: m.username.clone(),
      recipient: m.recipient.clone(),
      message: m.message.clone(),
      created_at: m.created_at.clone(),
      read_by_me: m.seen_by.iter().any(|u| u.eq_ignore_ascii_case(&me)),
      seen: m.seen_by.len() > 1,
    })
    .collect();
  Json(json!({ "me": me, "users": users, "messages": msgs })).into_response()
}

async fn api_chat_post(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Json(req): Json<ChatPostRequest>,
) -> Result<impl IntoResponse, ApiError> {
  let (_, me) = require_user(&st, &headers, None).map_err(|_| ApiError {
    status: StatusCode::UNAUTHORIZED,
    code: "UNAUTH",
    message: "Authentication required".into(),
  })?;
  req.validate()?;

  let msg = req.message.trim().to_string();
  let rec_raw = req.recipient.trim();
  let is_broadcast = rec_raw.is_empty() || rec_raw.eq_ignore_ascii_case("ALL");

  {
    let mut store = st.store.lock().unwrap();
    security::rbac::require_permission(
      &store,
      &me,
      security::rbac::Permission::OperateFloor,
    )?;

    let canonical_rec = if is_broadcast {
      "ALL".to_string()
    } else {
      let target = store
        .users
        .iter()
        .find(|u| u.username.eq_ignore_ascii_case(rec_raw))
        .ok_or_else(|| {
          ApiError::not_found(
            "RECIPIENT_NOT_FOUND",
            "Target operator not found.",
          )
        })?;
      target.username.clone()
    };

    let id = store.alloc_id();
    store.chat.push(ChatMessage {
      id,
      username: me.clone(),
      recipient: canonical_rec,
      message: msg,
      created_at: Local::now().format("%I:%M %p").to_string(),
      seen_by: vec![me],
    });
    save_store(&mut store);
  }

  broadcast_event(&st.tx, "chat", None);
  Ok((StatusCode::CREATED, Json(json!({ "ok": true }))))
}

async fn api_chat_read(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Form(f): Form<HashMap<String, String>>,
) -> impl IntoResponse {
  let (_, me) = match require_user(&st, &headers, None) {
    Ok(v) => v,
    Err(r) => return r,
  };
  let peer = f.get("peer").map(|s| s.as_str()).unwrap_or("ALL");
  let mut changed = false;
  {
    let mut store = st.store.lock().unwrap();
    for m in &mut store.chat {
      let in_thread = if peer == "ALL" {
        m.recipient == "ALL"
      } else {
        (m.username.eq_ignore_ascii_case(peer)
          && m.recipient.eq_ignore_ascii_case(&me))
          || (m.username.eq_ignore_ascii_case(&me)
            && m.recipient.eq_ignore_ascii_case(peer))
      };
      if in_thread && !m.seen_by.iter().any(|u| u.eq_ignore_ascii_case(&me)) {
        m.seen_by.push(me.clone());
        changed = true;
      }
    }
    if changed {
      save_store(&mut store);
    }
  }
  if changed {
    broadcast_event(&st.tx, "chat", None);
  }
  Json(json!({ "ok": true })).into_response()
}

async fn api_job_incident(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(id): Path<i64>,
  Json(req): Json<IncidentCreateRequest>,
) -> Result<impl IntoResponse, ApiError> {
  let (_, actor) = require_user(&st, &headers, None).map_err(|_| ApiError {
    status: StatusCode::UNAUTHORIZED,
    code: "UNAUTH",
    message: "Authentication required".into(),
  })?;
  req.validate()?;

  let reason = req.reason.trim().to_string();
  let label = req.kind.label();

  let jnum = {
    let mut store = st.store.lock().unwrap();
    security::rbac::require_permission(
      &store,
      &actor,
      security::rbac::Permission::OperateFloor,
    )?;

    let nid = store.alloc_id();
    let inc_id = store.alloc_id();
    let today = Local::now().format("%Y-%m-%d").to_string();

    let (jnum, jname) = {
      let j = store.jobs.iter_mut().find(|j| j.id == id).ok_or_else(|| {
        ApiError::not_found("JOB_NOT_FOUND", "Job not found.")
      })?;
      j.status = JobStatus::ReworkRequired;
      let jnum = j.job_number.clone();
      let jname = j.job_name.clone();
      let fault_tag = if req.ccc_fault { " [CCC Fault]" } else { "" };
      j.notes.push(NoteRecord {
        id: nid,
        note_text: format!("[{}{}] {}", label, fault_tag, reason),
        created_at: today.clone(),
        author: actor.clone(),
      });
      (jnum, jname)
    };

    store.incidents.push(db::IncidentLogEntry {
      id: inc_id,
      job_id: id,
      job_number: jnum.clone(),
      job_name: jname,
      kind: req.kind,
      reason: reason.clone(),
      ccc_fault: req.ccc_fault,
      created_at: today,
      timestamp_ms: now_ms(),
      reported_by: actor.clone(),
    });
    save_store(&mut store);
    jnum
  };

  security::audit::append_audit_event(
    db::SQLITE_DB_FILE,
    now_ms(),
    &actor,
    "INCIDENT_LOGGED",
    &format!("Job #{} (id={})", jnum, id),
    &format!("{} (ccc_fault={}): {}", label, req.ccc_fault, reason),
  );
  broadcast_event(
    &st.tx,
    "jobs",
    Some(&format!("{} logged a {} on Job #{}.", actor, label, jnum)),
  );
  Ok((StatusCode::CREATED, Json(json!({ "ok": true }))))
}

async fn api_telemetry_ping(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> impl IntoResponse {
  if require_user(&st, &headers, None).is_err() {
    return StatusCode::UNAUTHORIZED.into_response();
  }
  st.total_active_secs.fetch_add(15, Ordering::Relaxed);
  Json(json!({ "ok": true })).into_response()
}

async fn api_analytics(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
  let _ = match require_user(&st, &headers, None) {
    Ok(v) => v,
    Err(r) => return r,
  };
  let period = q.get("period").map(|s| s.as_str()).unwrap_or("week");
  let store = st.store.lock().unwrap();
  let report = calc::compute_analytics(&store, period, now_ms());
  let active_sessions = st.auth.lock().unwrap().sessions.len();
  let active_jobs = store.jobs.iter().filter(|j| j.status.is_open()).count();
  let completed_jobs =
    store.jobs.iter().filter(|j| !j.status.is_open()).count();

  Json(json!({
      "report": report,
      "telemetry": {
          "visits": st.total_visits.load(Ordering::Relaxed),
          "active_secs": st.total_active_secs.load(Ordering::Relaxed),
          "active_sessions": active_sessions,
          "active_jobs": active_jobs,
          "completed_jobs": completed_jobs,
          "inventory_skus": store.inventory.len()
      }
  }))
  .into_response()
}

async fn ui_analytics(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
  if require_user(&st, &headers, None).is_err() {
    return (StatusCode::UNAUTHORIZED, Html("Unauthorized".to_string()))
      .into_response();
  }
  let period = q.get("period").map(|s| s.as_str()).unwrap_or("week");
  let session_secs = q
    .get("sessionSecs")
    .and_then(|s| s.parse::<u64>().ok())
    .unwrap_or(0);

  let (report_val, telem_val) = {
    let store = st.store.lock().unwrap();
    let report = calc::compute_analytics(&store, period, now_ms());
    let active_sessions = st.auth.lock().unwrap().sessions.len();
    let active_jobs = store.jobs.iter().filter(|j| j.status.is_open()).count();
    let completed_jobs =
      store.jobs.iter().filter(|j| !j.status.is_open()).count();
    (
      serde_json::to_value(report).unwrap_or_default(),
      json!({
        "visits": st.total_visits.load(Ordering::Relaxed),
        "active_secs": st.total_active_secs.load(Ordering::Relaxed),
        "active_sessions": active_sessions,
        "active_jobs": active_jobs,
        "completed_jobs": completed_jobs
      }),
    )
  };

  let client = reqwest::Client::builder()
    .timeout(std::time::Duration::from_secs(2))
    .build()
    .unwrap();
  let fc_url = "http://127.0.0.1:5001/forecast";
  let fc_val = match client
    .get(fc_url)
    .header("X-Internal-Token", ml_internal_token())
    .send()
    .await
  {
    Ok(r) => r.json::<serde_json::Value>().await.ok(),
    Err(_) => None,
  };

  Html(ui_render::render_analytics_html(
    &report_val,
    &telem_val,
    fc_val.as_ref(),
    session_secs,
  ))
  .into_response()
}

async fn ui_inventory(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
  if require_user(&st, &headers, None).is_err() {
    return (StatusCode::UNAUTHORIZED, Html("Unauthorized".to_string()))
      .into_response();
  }
  let search = q.get("q").map(|s| s.as_str()).unwrap_or("");
  let cat = q.get("cat").map(|s| s.as_str()).unwrap_or("All");
  let store = st.store.lock().unwrap();
  Html(ui_render::render_inventory_html(
    &store.inventory,
    search,
    cat,
  ))
  .into_response()
}

async fn ui_hub(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> impl IntoResponse {
  if require_user(&st, &headers, None).is_err() {
    return (StatusCode::UNAUTHORIZED, Html(String::new())).into_response();
  }
  let store = st.store.lock().unwrap();
  Html(ui_render::render_hub_pulse_html(&store)).into_response()
}

async fn ui_jobs_list(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
  if require_user(&st, &headers, None).is_err() {
    return (StatusCode::UNAUTHORIZED, Html(String::new())).into_response();
  }
  let tab = q.get("tab").map(|s| s.as_str()).unwrap_or("active");
  let search = q.get("q").map(|s| s.as_str()).unwrap_or("");
  let sel_id = q.get("selectedId").and_then(|s| s.parse::<i64>().ok());
  let store = st.store.lock().unwrap();
  Html(ui_render::render_jobs_list_html(
    &store.jobs,
    tab,
    search,
    sel_id,
  ))
  .into_response()
}

async fn ui_hinge_jobs(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
  if require_user(&st, &headers, None).is_err() {
    return (StatusCode::UNAUTHORIZED, Html(String::new())).into_response();
  }
  let sel_id = q.get("selectedId").and_then(|s| s.parse::<i64>().ok());
  let store = st.store.lock().unwrap();
  Html(ui_render::render_hinge_jobs_html(&store.jobs, sel_id)).into_response()
}

async fn ui_hinge_detail(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(id): Path<i64>,
  Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
  if require_user(&st, &headers, None).is_err() {
    return (StatusCode::UNAUTHORIZED, Html(String::new())).into_response();
  }
  let mm = q
    .get("mm")
    .and_then(|s| s.parse::<f64>().ok())
    .unwrap_or(128.0);
  let custom = q.get("custom").map(|s| s == "1").unwrap_or(false);
  let idx = q
    .get("idx")
    .and_then(|s| s.parse::<usize>().ok())
    .unwrap_or(0);

  let store = st.store.lock().unwrap();
  let Some(j) = store.jobs.iter().find(|x| x.id == id) else {
    return (StatusCode::NOT_FOUND, Html("Job not found".to_string()))
      .into_response();
  };
  let drills_val = serde_json::to_value(calc::compute_drawer_drills(j, mm))
    .unwrap_or_default();
  let drills_arr = drills_val.as_array().cloned().unwrap_or_default();
  Html(ui_render::render_hinge_calc_html(
    j,
    &drills_arr,
    mm,
    custom,
    idx,
  ))
  .into_response()
}

async fn ui_chat(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
  let Ok((_, me)) = require_user(&st, &headers, None) else {
    return (StatusCode::UNAUTHORIZED, Json(json!({}))).into_response();
  };
  let active_peer = q.get("peer").map(|s| s.as_str()).unwrap_or("ALL");

  let online_users: std::collections::HashSet<String> = {
    let auth = st.auth.lock().unwrap();
    let now = now_ms();
    auth
      .sessions
      .values()
      .filter(|s| {
        s.expires_ms > now && now.saturating_sub(s.last_seen_ms) < 120_000
      })
      .map(|s| s.username.clone())
      .collect()
  };

  let (users_val, msgs_val) = {
    let store = st.store.lock().unwrap();
    let users: Vec<serde_json::Value> = store
      .users
      .iter()
      .map(|u| {
        json!({
          "username": u.username,
          "online": online_users.contains(&u.username)
        })
      })
      .collect();

    let msgs: Vec<serde_json::Value> = store
      .chat
      .iter()
      .map(|m| {
        let read_by_me = m.username == me || m.seen_by.iter().any(|s| s == &me);
        let seen = if m.recipient == "ALL" {
          m.seen_by.iter().any(|s| s != &m.username)
        } else {
          m.seen_by.iter().any(|s| s == &m.recipient)
        };
        json!({
          "id": m.id,
          "username": m.username,
          "recipient": m.recipient,
          "message": m.message,
          "created_at": m.created_at,
          "readByMe": read_by_me,
          "seen": seen
        })
      })
      .collect();
    (users, msgs)
  };

  let (fab, roster, title, feed) =
    ui_render::render_chat_html(&me, active_peer, &users_val, &msgs_val);
  Json(json!({ "fab": fab, "roster": roster, "title": title, "feed": feed }))
    .into_response()
}

async fn ui_tpl_jobs(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Query(q): Query<HashMap<String, String>>,
) -> impl IntoResponse {
  if require_user(&st, &headers, None).is_err() {
    return (StatusCode::UNAUTHORIZED, Html(String::new())).into_response();
  }
  let focused_id = q.get("focusedId").and_then(|s| s.parse::<i64>().ok());
  let selected_ids: std::collections::HashSet<i64> = q
    .get("selected")
    .map(|s| {
      s.split(',')
        .filter_map(|p| p.trim().parse::<i64>().ok())
        .collect()
    })
    .unwrap_or_default();
  let store = st.store.lock().unwrap();
  Html(ui_render::render_tpl_jobs_html(
    &store.jobs,
    &selected_ids,
    focused_id,
  ))
  .into_response()
}

async fn ui_admin(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> impl IntoResponse {
  let Ok((_, actor)) = require_user(&st, &headers, None) else {
    return (StatusCode::UNAUTHORIZED, Html("Unauthorized".to_string()))
      .into_response();
  };
  let users = {
    let store = st.store.lock().unwrap();
    if security::rbac::require_permission(
      &store,
      &actor,
      security::rbac::Permission::ManageUsers,
    )
    .is_err()
    {
      return (
        StatusCode::FORBIDDEN,
        Html(r##"<div style="padding:16px;color:#ff8fa3;">Admin access required to view the Security &amp; Audit Console.</div>"##.to_string()),
      )
        .into_response();
    }
    store.users.clone()
  };

  let entries_val = serde_json::to_value(security::audit::list_recent_audit(
    db::SQLITE_DB_FILE,
    100,
  ))
  .unwrap_or_default();
  let verify_val = serde_json::to_value(security::audit::verify_audit_chain(
    db::SQLITE_DB_FILE,
  ))
  .unwrap_or_default();

  let digest_val = if let Ok(client) = reqwest::Client::builder()
    .timeout(std::time::Duration::from_millis(1500))
    .build()
  {
    match client
      .get("http://127.0.0.1:5001/health/audit-digest")
      .header("X-Internal-Token", ml_internal_token())
      .send()
      .await
    {
      Ok(r) => r.json::<serde_json::Value>().await.ok(),
      Err(_) => None,
    }
  } else {
    None
  };

  let empty = Vec::new();
  let entries_arr = entries_val.as_array().unwrap_or(&empty);

  Html(ui_render::render_admin_html(
    &users,
    &verify_val,
    entries_arr,
    digest_val.as_ref(),
  ))
  .into_response()
}

#[derive(serde::Deserialize)]
struct SetUserRoleRequest {
  username: String,
  role: db::UserRole,
}

async fn api_users_list(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
  let (_, actor) = require_user(&st, &headers, None).map_err(|_| ApiError {
    status: StatusCode::UNAUTHORIZED,
    code: "UNAUTH",
    message: "Authentication required".into(),
  })?;
  let store = st.store.lock().unwrap();
  security::rbac::require_permission(
    &store,
    &actor,
    security::rbac::Permission::ManageUsers,
  )?;
  let list: Vec<_> = store
    .users
    .iter()
    .map(|u| {
      json!({
          "id": u.id,
          "username": u.username,
          "role": u.role,
          "created_at": u.created_at
      })
    })
    .collect();
  Ok(Json(list))
}

async fn api_user_set_role(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Json(req): Json<SetUserRoleRequest>,
) -> Result<impl IntoResponse, ApiError> {
  let (_, actor) = require_user(&st, &headers, None).map_err(|_| ApiError {
    status: StatusCode::UNAUTHORIZED,
    code: "UNAUTH",
    message: "Authentication required".into(),
  })?;

  let target_user = req.username.trim();
  let old_role = {
    let mut store = st.store.lock().unwrap();
    let prev_role = security::rbac::validate_role_change(
      &store,
      &actor,
      target_user,
      req.role,
    )?;

    if prev_role == req.role {
      return Ok(Json(json!({ "ok": true })));
    }

    let u = store
      .users
      .iter_mut()
      .find(|u| u.username.eq_ignore_ascii_case(target_user))
      .ok_or_else(|| {
        ApiError::not_found("USER_NOT_FOUND", "Operator not found.")
      })?;
    u.role = req.role;
    save_store(&mut store);
    prev_role
  };

  security::audit::append_audit_event(
    db::SQLITE_DB_FILE,
    now_ms(),
    &actor,
    "ROLE_CHANGED",
    target_user,
    &format!("Changed role from {:?} to {:?}", old_role, req.role),
  );

  Ok(Json(json!({ "ok": true })))
}

async fn api_audit_list(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
  let (_, actor) = require_user(&st, &headers, None).map_err(|_| ApiError {
    status: StatusCode::UNAUTHORIZED,
    code: "UNAUTH",
    message: "Authentication required".into(),
  })?;
  {
    let store = st.store.lock().unwrap();
    security::rbac::require_permission(
      &store,
      &actor,
      security::rbac::Permission::ManageUsers,
    )?;
  }
  let entries = security::audit::list_recent_audit(db::SQLITE_DB_FILE, 100);
  let verify = security::audit::verify_audit_chain(db::SQLITE_DB_FILE);
  Ok(Json(json!({ "verify": verify, "entries": entries })))
}

#[derive(serde::Deserialize)]
struct AutoNestHttpRequest {
  #[serde(default)]
  tables: Vec<calc::NestedBedDto>,
  #[serde(rename = "lockedColor", default)]
  locked_color: Option<String>,
  #[serde(default)]
  candidates: Vec<calc::AutoNestCandidate>,
}

async fn api_auto_nest(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Json(req): Json<AutoNestHttpRequest>,
) -> Result<impl IntoResponse, ApiError> {
  let (_, actor) = require_user(&st, &headers, None).map_err(|_| ApiError {
    status: StatusCode::UNAUTHORIZED,
    code: "UNAUTH",
    message: "Authentication required".into(),
  })?;
  let result = calc::auto_nest_tables(
    req.tables,
    req.locked_color,
    &req.candidates,
    now_ms(),
  );
  {
    let mut store = st.store.lock().unwrap();
    if let Ok(serialized) = serde_json::to_string(&result) {
      store.live_table_json = serialized;
      save_store(&mut store);
    }
  }
  broadcast_event(
    &st.tx,
    "table",
    Some(&format!(
      "{} auto-nested {} piece(s) across {} press bed(s).",
      actor,
      result.placed_count,
      result.tables.len()
    )),
  );
  Ok(Json(result))
}

async fn api_backup_now(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
  let (_, actor) = require_user(&st, &headers, None).map_err(|_| ApiError {
    status: StatusCode::UNAUTHORIZED,
    code: "UNAUTH",
    message: "Authentication required".into(),
  })?;
  {
    let store = st.store.lock().unwrap();
    security::rbac::require_permission(
      &store,
      &actor,
      security::rbac::Permission::ManageUsers,
    )?;
  }
  let path = db::create_hot_backup()
    .map_err(|e| ApiError::bad_request("BACKUP_FAILED", e))?;
  security::audit::append_audit_event(
    db::SQLITE_DB_FILE,
    now_ms(),
    &actor,
    "SQLITE_BACKUP",
    &path,
    "Created transactional SQLite VACUUM INTO snapshot",
  );
  Ok(Json(json!({ "ok": true, "path": path })))
}

async fn security_headers_mw(
  req: axum::extract::Request,
  next: axum::middleware::Next,
) -> axum::response::Response {
  let method = req.method().clone();
  let is_mutating = matches!(
    method,
    axum::http::Method::POST
      | axum::http::Method::PUT
      | axum::http::Method::PATCH
      | axum::http::Method::DELETE
  );

  if is_mutating {
    let xrw = req
      .headers()
      .get("x-requested-with")
      .and_then(|v| v.to_str().ok())
      .unwrap_or("");
    if xrw != "ThermoTS" {
      return (
        StatusCode::FORBIDDEN,
        Json(json!({ "code": "CSRF_HEADER_MISSING", "error": "Blocked cross-origin or non-browser mutation." })),
      )
        .into_response();
    }

    if let Some(origin) = req
      .headers()
      .get(header::ORIGIN)
      .and_then(|v| v.to_str().ok())
    {
      let allowed_origin =
        origin == "http://127.0.0.1:3000" || origin == "http://localhost:3000";
      if !allowed_origin {
        return (
          StatusCode::FORBIDDEN,
          Json(json!({ "code": "CSRF_ORIGIN_BLOCKED", "error": "Cross-origin request blocked." })),
        )
          .into_response();
      }
    }
  }

  let mut res = next.run(req).await;
  let h = res.headers_mut();
  h.insert(
    header::CONTENT_SECURITY_POLICY,
    header::HeaderValue::from_static(
      "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'",
    ),
  );
  h.insert(
    header::X_CONTENT_TYPE_OPTIONS,
    header::HeaderValue::from_static("nosniff"),
  );
  h.insert(
    header::X_FRAME_OPTIONS,
    header::HeaderValue::from_static("DENY"),
  );
  h.insert(
    header::REFERRER_POLICY,
    header::HeaderValue::from_static("no-referrer"),
  );
  h.insert(
    header::HeaderName::from_static("permissions-policy"),
    header::HeaderValue::from_static(
      "camera=(), microphone=(), geolocation=(), payment=()",
    ),
  );
  h.insert(
    header::HeaderName::from_static("cross-origin-opener-policy"),
    header::HeaderValue::from_static("same-origin"),
  );
  res
}

async fn api_reorder_alerts_list(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
  if require_user(&st, &headers, None).is_err() {
    return Err(ApiError {
      status: StatusCode::UNAUTHORIZED,
      code: "UNAUTH",
      message: "Authentication required".into(),
    });
  }
  let store = st.store.lock().unwrap();
  let active: Vec<_> = store.alerts.iter().rev().take(50).cloned().collect();
  Ok(Json(active))
}

async fn api_reorder_alerts_ack(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
  if require_user(&st, &headers, None).is_err() {
    return Err(ApiError {
      status: StatusCode::UNAUTHORIZED,
      code: "UNAUTH",
      message: "Authentication required".into(),
    });
  }
  {
    let mut store = st.store.lock().unwrap();
    for a in &mut store.alerts {
      a.acknowledged = true;
    }
    save_store(&mut store);
  }
  broadcast_event(&st.tx, "inventory", None);
  Ok(Json(json!({ "ok": true })))
}

async fn api_ml_predict(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Json(payload): Json<serde_json::Value>,
) -> impl IntoResponse {
  if require_user(&st, &headers, None).is_err() {
    return (
      StatusCode::UNAUTHORIZED,
      Json(json!({ "error": "Unauthorized" })),
    )
      .into_response();
  }
  let client = reqwest::Client::builder()
    .timeout(std::time::Duration::from_secs(3))
    .build()
    .unwrap();
  match client
    .post("http://127.0.0.1:5001/predict")
    .header("X-Internal-Token", ml_internal_token())
    .json(&payload)
    .send()
    .await
  {
    Ok(r) => match r.json::<serde_json::Value>().await {
      Ok(data) => Json(data).into_response(),
      Err(_) => (
        StatusCode::BAD_GATEWAY,
        Json(json!({ "error": "Bad ML response" })),
      )
        .into_response(),
    },
    Err(_) => (
      StatusCode::SERVICE_UNAVAILABLE,
      Json(json!({ "error": "ML offline" })),
    )
      .into_response(),
  }
}

async fn api_ml_retrain(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> impl IntoResponse {
  let Ok((_, actor)) = require_user(&st, &headers, None) else {
    return (
      StatusCode::UNAUTHORIZED,
      Json(json!({ "error": "Unauthorized" })),
    )
      .into_response();
  };
  {
    let store = st.store.lock().unwrap();
    if let Err(err) = security::rbac::require_permission(
      &store,
      &actor,
      security::rbac::Permission::OperateFloor,
    ) {
      return err.into_response();
    }
  }
  let client = reqwest::Client::builder()
    .timeout(std::time::Duration::from_secs(15))
    .build()
    .unwrap();
  match client
    .post("http://127.0.0.1:5001/retrain")
    .header("X-Internal-Token", ml_internal_token())
    .send()
    .await
  {
    Ok(r) => match r.json::<serde_json::Value>().await {
      Ok(data) => Json(data).into_response(),
      Err(_) => (
        StatusCode::BAD_GATEWAY,
        Json(json!({ "error": "Bad ML response" })),
      )
        .into_response(),
    },
    Err(_) => (
      StatusCode::SERVICE_UNAVAILABLE,
      Json(json!({ "error": "ML sidecar offline" })),
    )
      .into_response(),
  }
}

async fn api_ml_forecast(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> impl IntoResponse {
  if require_user(&st, &headers, None).is_err() {
    return (
      StatusCode::UNAUTHORIZED,
      Json(json!({ "error": "Unauthorized" })),
    )
      .into_response();
  }
  let client = reqwest::Client::builder()
    .timeout(std::time::Duration::from_secs(3))
    .build()
    .unwrap();
  match client
    .get("http://127.0.0.1:5001/forecast")
    .header("X-Internal-Token", ml_internal_token())
    .send()
    .await
  {
    Ok(r) => match r.json::<serde_json::Value>().await {
      Ok(data) => Json(data).into_response(),
      Err(_) => (
        StatusCode::BAD_GATEWAY,
        Json(json!({ "error": "Bad ML response" })),
      )
        .into_response(),
    },
    Err(_) => (
      StatusCode::SERVICE_UNAVAILABLE,
      Json(json!({ "error": "ML offline" })),
    )
      .into_response(),
  }
}

async fn api_job_traveler_pdf(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
  Path(id): Path<i64>,
) -> impl IntoResponse {
  if require_user(&st, &headers, None).is_err() {
    return (StatusCode::UNAUTHORIZED, "Unauthorized").into_response();
  }
  let client = reqwest::Client::builder()
    .timeout(std::time::Duration::from_secs(6))
    .build()
    .unwrap();
  let url = format!("{}{}{}", "http://127.0.0.1", ":5001/traveler/", id);
  match client
    .get(&url)
    .header("X-Internal-Token", ml_internal_token())
    .send()
    .await
  {
    Ok(r) if r.status().is_success() => match r.bytes().await {
      Ok(bytes) => (
        [
          (header::CONTENT_TYPE, "application/pdf".to_string()),
          (
            header::CONTENT_DISPOSITION,
            format!("inline; filename=\"traveler_job_{}.pdf\"", id),
          ),
        ],
        bytes,
      )
        .into_response(),
      Err(_) => (StatusCode::BAD_GATEWAY, "Failed reading PDF").into_response(),
    },
    Ok(r) => (
      StatusCode::from_u16(r.status().as_u16())
        .unwrap_or(StatusCode::BAD_GATEWAY),
      "Traveler generation failed",
    )
      .into_response(),
    Err(_) => {
      (StatusCode::SERVICE_UNAVAILABLE, "PDF sidecar offline").into_response()
    }
  }
}

async fn api_health_digest(
  State(st): State<Arc<AppState>>,
  headers: HeaderMap,
) -> impl IntoResponse {
  if require_user(&st, &headers, None).is_err() {
    return (
      StatusCode::UNAUTHORIZED,
      Json(json!({ "error": "Unauthorized" })),
    )
      .into_response();
  }
  let client = reqwest::Client::builder()
    .timeout(std::time::Duration::from_secs(4))
    .build()
    .unwrap();
  match client
    .get("http://127.0.0.1:5001/health/audit-digest")
    .header("X-Internal-Token", ml_internal_token())
    .send()
    .await
  {
    Ok(r) => match r.json::<serde_json::Value>().await {
      Ok(data) => Json(data).into_response(),
      Err(_) => (
        StatusCode::BAD_GATEWAY,
        Json(json!({ "error": "Bad digest response" })),
      )
        .into_response(),
    },
    Err(_) => (
      StatusCode::SERVICE_UNAVAILABLE,
      Json(json!({ "error": "Sidecar offline" })),
    )
      .into_response(),
  }
}

async fn run_axum_server() {
  let (tx, _) = broadcast::channel::<String>(128);
  let state = Arc::new(AppState {
    store: load_store(),
    auth: Mutex::new(AuthState::default()),
    reg_guard: Mutex::new(security::reg_sec::RegGuardState::default()),
    tx,
    total_visits: AtomicU64::new(1),
    total_active_secs: AtomicU64::new(0),
    store_dirty: std::sync::atomic::AtomicBool::new(false),
  });

  let flush_state = Arc::clone(&state);
  tokio::spawn(async move {
    let mut flush_tick = tokio::time::interval(Duration::from_millis(250));
    loop {
      flush_tick.tick().await;
      if flush_state.store_dirty.swap(false, Ordering::AcqRel) {
        let mut store = flush_state.store.lock().unwrap();
        save_store(&mut store);
      }
    }
  });

  let sweep_state = Arc::clone(&state);
  tokio::spawn(async move {
    let mut tick = tokio::time::interval(Duration::from_secs(60));
    let _ = db::create_hot_backup();
    loop {
      tick.tick().await;
      let changed = {
        let mut auth = sweep_state.auth.lock().unwrap();
        security::memory::sweep_auth_memory(&mut auth, now_ms())
      };
      if changed {
        auth::save_sessions(&sweep_state.auth.lock().unwrap());
      }
      security::memory::compact_thermo_store(
        &mut sweep_state.store.lock().unwrap(),
      )
      .ok();
    }
  });

  let app = Router::new()
    .route("/", get(serve_index))
    .route("/js/:file", get(serve_js))
    .route("/api/auth/captcha", get(api_captcha))
    .route("/api/auth/register", post(api_register))
    .route("/api/auth/login", post(api_login))
    .route("/api/auth/me", get(api_me))
    .route("/api/auth/logout", post(api_logout))
    .route("/api/auth/sessions", get(api_sessions))
    .route("/api/auth/revoke", post(api_revoke))
    .route("/api/events", get(api_sse))
    .route("/api/alerts", post(api_alerts))
    .route("/api/jobs", get(api_jobs_list).post(api_job_create))
    .route(
      "/api/jobs/:id",
      get(api_job_detail)
        .put(api_job_update)
        .delete(api_job_delete),
    )
    .route("/api/jobs/:id/support-pieces", get(api_job_support_pieces))
    .route("/api/jobs/:id/drills", get(api_job_drills))
    .route("/api/jobs/:id/status", post(api_job_status))
    .route("/api/jobs/:id/notes", post(api_job_notes))
    .route("/api/jobs/:id/runs", post(api_job_runs))
    .route("/api/jobs/:id/incident", post(api_job_incident))
    .route("/api/inventory", get(api_inv_list).post(api_inv_create))
    .route("/api/inventory/:id/adjust", post(api_inv_adjust))
    .route("/api/inventory/:id", delete(api_inv_delete))
    .route("/api/table-state", get(api_table_get).post(api_table_post))
    .route("/api/export/jobs.csv", get(api_export_jobs))
    .route("/api/export/inventory.csv", get(api_export_inventory))
    .route("/api/export/hinge/:id.csv", get(api_export_hinge))
    .route("/api/chat", get(api_chat_get).post(api_chat_post))
    .route("/api/chat/read", post(api_chat_read))
    .route("/api/analytics", get(api_analytics))
    .route("/api/telemetry/ping", post(api_telemetry_ping))
    .route("/api/audit", get(api_audit_list))
    .route("/api/nest/auto", post(api_auto_nest))
    .route("/api/backup", post(api_backup_now))
    .route("/api/admin/users", get(api_users_list))
    .route("/api/admin/users/role", post(api_user_set_role))
    .route("/api/reorder-alerts", get(api_reorder_alerts_list))
    .route("/api/reorder-alerts/ack", post(api_reorder_alerts_ack))
    .route("/api/ml/predict", post(api_ml_predict))
    .route("/api/ml/retrain", post(api_ml_retrain))
    .route("/api/ml/forecast", get(api_ml_forecast))
    .route("/ui/jobs/:id", get(ui_job_detail))
    .route("/ui/analytics", get(ui_analytics))
    .route("/ui/inventory", get(ui_inventory))
    .route("/ui/hub", get(ui_hub))
    .route("/ui/jobs", get(ui_jobs_list))
    .route("/ui/hinge", get(ui_hinge_jobs))
    .route("/ui/hinge/:id", get(ui_hinge_detail))
    .route("/ui/chat", get(ui_chat))
    .route("/ui/tpl-jobs", get(ui_tpl_jobs))
    .route("/ui/admin", get(ui_admin))
    .route("/api/jobs/:id/traveler.pdf", get(api_job_traveler_pdf))
    .route("/api/health/digest", get(api_health_digest))
    .layer(axum::middleware::from_fn(security_headers_mw))
    .with_state(state);
  let bind_addr = std::env::var("THERMO_BIND_ADDR")
    .unwrap_or_else(|_| "127.0.0.1:3000".into());
  if let Ok(listener) = tokio::net::TcpListener::bind(&bind_addr).await {
    println!("Thermo.TS Rust Server running at http://{}", bind_addr);
    let _ = axum::serve(
      listener,
      app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await;
  }
}

fn ml_internal_token() -> &'static str {
  static ML_TOKEN: std::sync::OnceLock<String> = std::sync::OnceLock::new();
  ML_TOKEN.get_or_init(|| {
    use rand::RngCore;
    let mut buf = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut buf);
    buf.iter().map(|b| format!("{:02x}", b)).collect()
  })
}

fn spawn_ml_sidecar() -> Option<std::process::Child> {
  if std::net::TcpStream::connect("127.0.0.1:5001").is_ok() {
    return None;
  }
  let home = std::env::var("HOME").unwrap_or_else(|_| "/home/zach".into());
  let uvicorn = format!("{}/projects/thermo_ml_env/bin/uvicorn", home);
  let app_dir = format!("{}/projects/thermo_rs/ml", home);
  let log_path = format!("{}/ml.log", app_dir);
  let log_file = std::fs::File::create(&log_path).ok()?;

  std::process::Command::new(&uvicorn)
    .env("THERMO_ML_TOKEN", ml_internal_token())
    .args([
      "ml_service:app",
      "--app-dir",
      &app_dir,
      "--host",
      "127.0.0.1",
      "--port",
      "5001",
    ])
    .stdout(log_file.try_clone().ok()?)
    .stderr(log_file)
    .spawn()
    .ok()
}

fn main() {
  #[cfg(target_os = "linux")]
  {
    if std::env::var("GDK_BACKEND").is_err() {
      unsafe {
        std::env::set_var("GDK_BACKEND", "x11");
      }
    }
    if std::env::var("WEBKIT_DISABLE_DMABUF_RENDERER").is_err() {
      unsafe {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
      }
    }
  }

  let mut ml_proc = spawn_ml_sidecar();

  std::thread::spawn(|| {
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(run_axum_server());
  });

  for _ in 0..50 {
    if std::net::TcpStream::connect("127.0.0.1:3000").is_ok() {
      break;
    }
    std::thread::sleep(std::time::Duration::from_millis(50));
  }

  let event_loop = EventLoop::new();
  let window = WindowBuilder::new()
    .with_title("Thermo.TS — Workshop Management & Nesting")
    .with_inner_size(LogicalSize::new(1360.0, 860.0))
    .build(&event_loop)
    .unwrap();

  let mut web_ctx =
    WebContext::new(Some(std::env::temp_dir().join("thermo_ts_webview2")));

  #[cfg(target_os = "linux")]
  let _webview = {
    use tao::platform::unix::WindowExtUnix;
    use wry::WebViewBuilderExtUnix;
    let vbox = window.default_vbox().unwrap();
    WebViewBuilder::with_web_context(&mut web_ctx)
      .with_url("http://127.0.0.1:3000")
      .with_devtools(true)
      .build_gtk(vbox)
      .unwrap()
  };

  #[cfg(not(target_os = "linux"))]
  let _webview = WebViewBuilder::with_web_context(&mut web_ctx)
    .with_url("http://127.0.0.1:3000")
    .with_devtools(true)
    .build(&window)
    .unwrap();

  event_loop.run(move |event, _, control_flow| {
    *control_flow = ControlFlow::Wait;
    if let TaoEvent::WindowEvent {
      event: WindowEvent::CloseRequested,
      ..
    } = event
    {
      if let Some(ref mut child) = ml_proc {
        let _ = child.kill();
        let _ = child.wait();
      }
      *control_flow = ControlFlow::Exit;
    }
  });
}

#[cfg(test)]
mod tests {
  use super::*;
  use std::collections::BTreeMap;

  #[test]
  fn test_closed_loop_inventory_deduction_and_alerts() {
    let mut inv = vec![
      InventoryItem {
        id: 1,
        name: "3/4 MDF 4x8".into(),
        category: "MDF Sheets".into(),
        quantity: 10.0,
        initial_quantity: 10.0,
        unit: "sheets".into(),
        min_threshold: 9.0,
        unit_cost: 35.0,
        notes: String::new(),
        updated_at: "2026-12-01".into(),
      },
      InventoryItem {
        id: 2,
        name: "Frost White 3D".into(),
        category: "Thermofoil Rolls".into(),
        quantity: 2.0,
        initial_quantity: 2.0,
        unit: "rolls".into(),
        min_threshold: 1.98,
        unit_cost: 220.0,
        notes: String::new(),
        updated_at: "2026-12-01".into(),
      },
    ];
    let mut sqft = BTreeMap::new();
    sqft.insert("Frost White".into(), 64.0);

    let res = calc::deduct_run_materials(&mut inv, &sqft, 1, "2026-12-01");
    assert_eq!(res.mdf_sheets_used, 2.0);
    assert_eq!(res.thermofoil_yards_used, 3.0);
    assert_eq!(inv[0].quantity, 8.0);
    assert_eq!(inv[1].quantity, 1.97);
    assert_eq!(res.low_stock_alerts.len(), 2);
  }

  #[test]
  fn test_analytics_and_rbac_integrity() {
    let mut store = ThermoStore::default();
    store.users.push(db::UserAccount {
      id: 1,
      username: "op1".into(),
      salt_hex: "00".into(),
      pass_hash_hex: "00".into(),
      pin_hash_hex: None,
      recovery_code_hash: "00".into(),
      created_at: "2026-12-01".into(),
      role: db::UserRole::Operator,
    });
    assert!(security::rbac::require_permission(
      &store,
      "op1",
      security::rbac::Permission::DeleteRecords
    )
    .is_err());

    store.jobs.push(JobRecord {
      id: 10,
      job_name: "Kitchen".into(),
      job_number: "1001".into(),
      creation_date: "2026-12-01".into(),
      installation_date: String::new(),
      thermofoil_ready_date: String::new(),
      paintable_mdf: false,
      color_verified: true,
      quote_price: 0.0,
      status: JobStatus::ReworkRequired,
      pieces: Vec::new(),
      notes: Vec::new(),
      room_width_in: 0.0,
      room_depth_in: 0.0,
      ceiling_height_in: 0.0,
    });
    store.incidents.push(db::IncidentLogEntry {
      id: 11,
      job_id: 10,
      job_number: "1001".into(),
      job_name: "Kitchen".into(),
      kind: db::IncidentKind::GoBack,
      reason: "Edge lift".into(),
      ccc_fault: true,
      created_at: "2026-12-01".into(),
      timestamp_ms: now_ms(),
      reported_by: "op1".into(),
    });

    let report = calc::compute_analytics(&store, "all", now_ms());
    assert_eq!(report.go_backs, 1);
    assert_eq!(report.go_back_job_pct, 100.0);
    assert_eq!(report.first_time_right_pct, 0.0);
  }
}
