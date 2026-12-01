#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod auth;
mod calc;
mod db;
mod security;

use auth::{
    generate_captcha, list_sessions, login_user, now_ms, register_user, revoke_sessions,
    validate_session, AuthState,
};
use axum::{
    body::Bytes,
    extract::{ConnectInfo, Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Json, Response,
    },
    routing::{delete, get, post},
    Form, Router,
};
use std::net::SocketAddr;
use calc::{
    build_hinge_csv, build_inventory_csv, build_jobs_csv, compute_drawer_drills, enrich_piece,
};
use chrono::Local;
use db::{load_store, save_job, save_store, ChatMessage, InventoryItem, NoteRecord, ThermoStore};
use serde::Serialize;
use serde_json::{json, Value};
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
use wry::{WebViewBuilder};
use std::sync::atomic::{AtomicU64, Ordering};

const INDEX_HTML: &str = include_str!("../index.html");
const AUTH_JS: &str = include_str!("../js/auth.js");
const APP_JS: &str = include_str!("../js/app.js");

struct AppState {
    store: Mutex<ThermoStore>,
    auth: Mutex<AuthState>,
    reg_guard: Mutex<security::reg_sec::RegGuardState>,
    tx: broadcast::Sender<String>,
    total_visits: AtomicU64,
    total_active_secs: AtomicU64,
}

fn broadcast_event(tx: &broadcast::Sender<String>, ev_type: &str, alert: Option<&str>) {
    let payload = match alert {
        Some(msg) if !msg.is_empty() => json!({ "type": ev_type, "alert": msg }).to_string(),
        _ => json!({ "type": ev_type }).to_string(),
    };
    let _ = tx.send(payload);
}

fn extract_token(headers: &HeaderMap, query: Option<&HashMap<String, String>>) -> String {
    if let Some(auth_val) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(tok) = auth_val.strip_prefix("Bearer ") {
            return tok.trim().to_string();
        }
    }
    if let Some(cookie_val) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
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
        None => Err((
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "Authentication required" })),
        )
            .into_response()),
    }
}

async fn serve_index(State(st): State<Arc<AppState>>) -> impl IntoResponse {
    st.total_visits.fetch_add(1, Ordering::Relaxed);
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], INDEX_HTML)
}

async fn serve_js(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(file): Path<String>,
) -> Response {
    if file != "auth.js" {
        if let Err(unauth) = require_user(&st, &headers, None) {
            return unauth;
        }
    }
    match file.as_str() {
        "auth.js" => (
            [(header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
            AUTH_JS,
        )
            .into_response(),
        "app.js" => (
            [(header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
            APP_JS,
        )
            .into_response(),
        _ => (StatusCode::NOT_FOUND, "JS file not found").into_response(),
    }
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
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response();
    }

    let ip_str = addr.ip().to_string();
    if let Err(e) = security::reg_sec::verify_geo_and_network(&ip_str, &headers) {
        security::memory::scrub_auth_form(&mut form);
        return (StatusCode::FORBIDDEN, Json(json!({ "error": e }))).into_response();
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
    .and_then(|_| security::reg_sec::validate_credential_hygiene(uname_in, pass_in, pin_in))
    {
        security::memory::scrub_auth_form(&mut form);
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response();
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
            return (StatusCode::BAD_GATEWAY, Json(json!({ "error": e }))).into_response();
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
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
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
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response();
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
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

async fn api_sse(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>>, Response> {
    let _ = require_user(&st, &headers, Some(&q))?;
    let rx = st.tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|res| match res {
        Ok(msg) => Some(Ok(Event::default().data(msg))),
        Err(_) => None,
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}
async fn api_me(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    match require_user(&st, &headers, None) {
        Ok((_, user)) => Json(json!({ "username": user })).into_response(),
        Err(r) => r,
    }
}

async fn api_logout(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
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

async fn api_sessions(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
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
        broadcast_event(&st.tx, "alert", Some(&format!("{} {}", actor, msg.trim())));
    }
    Json(json!({ "ok": true })).into_response()
}

async fn api_jobs_list(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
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
) -> impl IntoResponse {
    let _ = match require_user(&st, &headers, None) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let store = st.store.lock().unwrap();
    match store.jobs.iter().find(|j| j.id == id) {
        Some(j) => Json(j.clone()).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Job not found" })),
        )
            .into_response(),
    }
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
    Form(f): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    let (_, actor) = match require_user(&st, &headers, None) {
        Ok(v) => v,
        Err(r) => return r,
    };
    save_job(&mut st.store.lock().unwrap(), None, &f);
    broadcast_event(&st.tx, "jobs", Some(&format!("{} created a new job.", actor)));
    (StatusCode::CREATED, Json(json!({ "ok": true }))).into_response()
}

async fn api_job_update(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(f): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    let (_, actor) = match require_user(&st, &headers, None) {
        Ok(v) => v,
        Err(r) => return r,
    };
    save_job(&mut st.store.lock().unwrap(), Some(id), &f);
    broadcast_event(&st.tx, "jobs", Some(&format!("{} updated Job #{}.", actor, id)));
    Json(json!({ "ok": true })).into_response()
}

async fn api_job_status(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(f): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    let (_, actor) = match require_user(&st, &headers, None) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let status = f.get("status").cloned().unwrap_or_else(|| "active".into());
    {
        let mut store = st.store.lock().unwrap();
        if let Some(j) = store.jobs.iter_mut().find(|j| j.id == id) {
            j.status = status.clone();
        }
        save_store(&mut store);
    }
    broadcast_event(
        &st.tx,
        "jobs",
        Some(&format!("{} marked Job #{} as {}.", actor, id, status)),
    );
    Json(json!({ "ok": true })).into_response()
}

async fn api_job_notes(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(f): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    let (_, actor) = match require_user(&st, &headers, None) {
        Ok(v) => v,
        Err(r) => return r,
    };
    if let Some(txt) = f.get("note_text").filter(|t| !t.trim().is_empty()) {
        let mut store = st.store.lock().unwrap();
        let nid = store.next_id;
        store.next_id += 1;
        if let Some(j) = store.jobs.iter_mut().find(|j| j.id == id) {
            j.notes.push(NoteRecord {
                id: nid,
                note_text: txt.trim().to_string(),
                created_at: Local::now().format("%Y-%m-%d").to_string(),
            });
        }
        save_store(&mut store);
        broadcast_event(
            &st.tx,
            "jobs",
            Some(&format!("{} added a note to Job #{}.", actor, id)),
        );
    }
    (StatusCode::CREATED, Json(json!({ "ok": true }))).into_response()
}

async fn api_job_runs(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(f): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    let (_, actor) = match require_user(&st, &headers, None) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let tables_add: i64 = f.get("tables").and_then(|v| v.parse().ok()).unwrap_or(1).max(0);
    {
        let mut store = st.store.lock().unwrap();
        let mut logged_entries = Vec::new();
        let mut next_id = store.next_id;
        let now = now_ms();

        if let Some(j) = store.jobs.iter_mut().find(|j| j.id == id) {
            let jnum = j.job_number.clone();
            for p in &mut j.pieces {
                if let Some(add) = f.get(&format!("run_{}", p.id)).and_then(|v| v.parse::<i64>().ok()) {
                    let actual_add = add.max(0).min(p.quantity - p.completed_qty);
                    if actual_add > 0 {
                        p.completed_qty += actual_add;
                        let sq_ft = ((p.width * p.height) / 144.0) * (actual_add as f64);
                        logged_entries.push(db::RunLogEntry {
                            id: next_id,
                            job_id: id,
                            job_number: jnum.clone(),
                            color: p.color.clone(),
                            pieces_count: actual_add,
                            sq_ft,
                            tables_count: 0,
                            timestamp_ms: now,
                        });
                        next_id += 1;
                    }
                }
            }
            if let Some(first) = logged_entries.first_mut() {
                first.tables_count = tables_add;
            }
        }
        store.next_id = next_id;
        store.run_logs.extend(logged_entries);
        save_store(&mut store);
    }
    broadcast_event(
        &st.tx,
        "jobs",
        Some(&format!("{} recorded completed pieces on Job #{}.", actor, id)),
    );
    Json(json!({ "ok": true })).into_response()
}

async fn api_job_delete(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> impl IntoResponse {
    let (_, actor) = match require_user(&st, &headers, None) {
        Ok(v) => v,
        Err(r) => return r,
    };
    {
        let mut store = st.store.lock().unwrap();
        store.jobs.retain(|j| j.id != id);
        save_store(&mut store);
    }
    broadcast_event(&st.tx, "jobs", Some(&format!("{} deleted Job #{}.", actor, id)));
    Json(json!({ "ok": true })).into_response()
}
async fn api_inv_list(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    let _ = match require_user(&st, &headers, None) {
        Ok(v) => v,
        Err(r) => return r,
    };
    Json(st.store.lock().unwrap().inventory.clone()).into_response()
}

async fn api_inv_create(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Form(f): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    let (_, actor) = match require_user(&st, &headers, None) {
        Ok(v) => v,
        Err(r) => return r,
    };
    {
        let mut store = st.store.lock().unwrap();
        let id = store.next_id;
        store.next_id += 1;
        store.inventory.push(InventoryItem {
            id,
            name: f.get("name").cloned().unwrap_or_default(),
            category: f
                .get("category")
                .cloned()
                .unwrap_or_else(|| "Thermofoil Roll".into()),
            quantity: f.get("quantity").and_then(|v| v.parse().ok()).unwrap_or(0.0),
            unit: f.get("unit").cloned().unwrap_or_else(|| "pcs".into()),
            min_threshold: f
                .get("min_threshold")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.0),
            notes: f.get("notes").cloned().unwrap_or_default(),
        });
        save_store(&mut store);
    }
    broadcast_event(
        &st.tx,
        "inventory",
        Some(&format!("{} added an inventory item.", actor)),
    );
    (StatusCode::CREATED, Json(json!({ "ok": true }))).into_response()
}

async fn api_inv_adjust(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Form(f): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    let (_, actor) = match require_user(&st, &headers, None) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let delta: f64 = f.get("delta").and_then(|v| v.parse().ok()).unwrap_or(0.0);
    {
        let mut store = st.store.lock().unwrap();
        if let Some(it) = store.inventory.iter_mut().find(|it| it.id == id) {
            it.quantity = (it.quantity + delta).max(0.0);
        }
        save_store(&mut store);
    }
    broadcast_event(
        &st.tx,
        "inventory",
        Some(&format!("{} adjusted shop inventory.", actor)),
    );
    Json(json!({ "ok": true })).into_response()
}

async fn api_inv_delete(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> impl IntoResponse {
    let (_, actor) = match require_user(&st, &headers, None) {
        Ok(v) => v,
        Err(r) => return r,
    };
    {
        let mut store = st.store.lock().unwrap();
        store.inventory.retain(|it| it.id != id);
        save_store(&mut store);
    }
    broadcast_event(
        &st.tx,
        "inventory",
        Some(&format!("{} deleted an inventory item.", actor)),
    );
    Json(json!({ "ok": true })).into_response()
}

async fn api_table_get(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    let _ = match require_user(&st, &headers, None) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let raw = st.store.lock().unwrap().live_table_json.clone();
    ([(header::CONTENT_TYPE, "application/json; charset=utf-8")], raw).into_response()
}

async fn api_table_post(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let _ = match require_user(&st, &headers, None) {
        Ok(v) => v,
        Err(r) => return r,
    };
    if body.len() > security::memory::MAX_TABLE_STATE_BYTES {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({ "error": "Table payload exceeds 256 KB limit." })),
        )
            .into_response();
    }
    if let Ok(raw) = String::from_utf8(body.to_vec()) {
        if serde_json::from_str::<Value>(&raw).is_err() {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "Invalid JSON payload." })),
            )
                .into_response();
        }
        let mut store = st.store.lock().unwrap();
        store.live_table_json = raw;
        save_store(&mut store);
    }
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
    let tab = q.get("status").map(|s| s.as_str()).unwrap_or("active");
    let raw_csv = build_jobs_csv(&st.store.lock().unwrap().jobs, tab);
    let csv = match security::memory::finalize_csv_buffer(raw_csv) {
        Ok(c) => c,
        Err(e) => return (StatusCode::PAYLOAD_TOO_LARGE, Json(json!({ "error": e }))).into_response(),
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
        Err(e) => return (StatusCode::PAYLOAD_TOO_LARGE, Json(json!({ "error": e }))).into_response(),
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
            let csv = match security::memory::finalize_csv_buffer(build_hinge_csv(j, mm)) {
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

async fn api_chat_get(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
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
            let on = online_users.iter().any(|o| o.eq_ignore_ascii_case(&u.username));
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
    Form(f): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    let (_, me) = match require_user(&st, &headers, None) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let msg = f.get("message").map(|s| s.trim()).unwrap_or("");
    if msg.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Message cannot be empty." })),
        )
            .into_response();
    }
    if msg.chars().count() > security::memory::MAX_CHAT_MSG_CHARS {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Message exceeds 1,000 character limit." })),
        )
            .into_response();
    }
    let rec = f.get("recipient").cloned().unwrap_or_else(|| "ALL".into());
    {
        let mut store = st.store.lock().unwrap();
        let id = store.next_id;
        store.next_id += 1;
        store.chat.push(ChatMessage {
            id,
            username: me.clone(),
            recipient: rec,
            message: msg.to_string(),
            created_at: Local::now().format("%I:%M %p").to_string(),
            seen_by: vec![me],
        });
        save_store(&mut store);
    }
    broadcast_event(&st.tx, "chat", None);
    (StatusCode::CREATED, Json(json!({ "ok": true }))).into_response()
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
                (m.username.eq_ignore_ascii_case(peer) && m.recipient.eq_ignore_ascii_case(&me))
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
    Form(f): Form<HashMap<String, String>>,
) -> impl IntoResponse {
    let (_, actor) = match require_user(&st, &headers, None) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let kind = if f.get("kind").map(|s| s.as_str()) == Some("service_call") {
        "service_call"
    } else {
        "go_back"
    };
    let reason = f.get("reason").map(|s| s.trim()).unwrap_or("");
    if reason.is_empty() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Reason note is required." }))).into_response();
    }
    let ccc_fault = f.get("ccc_fault").map(|v| v == "1" || v.eq_ignore_ascii_case("true")).unwrap_or(false);
    let label = if kind == "service_call" { "Service Call" } else { "Go Back" };

    {
        let mut store = st.store.lock().unwrap();
        let nid = store.next_id;
        store.next_id += 2;
        let today = Local::now().format("%Y-%m-%d").to_string();
        let mut jnum = String::new();
        let mut jname = String::new();

        if let Some(j) = store.jobs.iter_mut().find(|j| j.id == id) {
            j.status = "active".to_string(); // Automatically reopens closed jobs
            jnum = j.job_number.clone();
            jname = j.job_name.clone();
            let fault_tag = if ccc_fault { " [CCC Fault]" } else { "" };
            j.notes.push(NoteRecord {
                id: nid,
                note_text: format!("[{}{}] {}", label, fault_tag, reason),
                created_at: today.clone(),
            });
        }
        if !jnum.is_empty() {
            store.incidents.push(db::IncidentLogEntry {
                id: nid + 1,
                job_id: id,
                job_number: jnum,
                job_name: jname,
                kind: kind.to_string(),
                reason: reason.to_string(),
                ccc_fault,
                created_at: today,
                timestamp_ms: now_ms(),
            });
        }
        save_store(&mut store);
    }
    broadcast_event(&st.tx, "jobs", Some(&format!("{} logged a {} on Job #{}.", actor, label, id)));
    (StatusCode::CREATED, Json(json!({ "ok": true }))).into_response()
}

async fn api_telemetry_ping(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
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
    let active_jobs = store.jobs.iter().filter(|j| j.status == "active").count();
    let completed_jobs = store.jobs.iter().filter(|j| j.status != "active").count();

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

async fn run_axum_server() {
    let (tx, _) = broadcast::channel::<String>(128);
    let state = Arc::new(AppState {
        store: load_store(),
        auth: Mutex::new(AuthState::default()),
        reg_guard: Mutex::new(security::reg_sec::RegGuardState::default()),
        tx,
        total_visits: AtomicU64::new(1), total_active_secs: AtomicU64::new(0)
    });

    let sweep_state = Arc::clone(&state);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(60));
            loop {
                tick.tick().await;
                let changed = {
                    let mut auth = sweep_state.auth.lock().unwrap();
                    security::memory::sweep_auth_memory(&mut auth, now_ms())
                };
                if changed {
                    auth::save_sessions(&sweep_state.auth.lock().unwrap());
                }
                security::memory::compact_thermo_store(&mut sweep_state.store.lock().unwrap()).ok();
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
        .route("/api/inventory", get(api_inv_list).post(api_inv_create))
        .route("/api/inventory/:id/adjust", post(api_inv_adjust))
        .route("/api/inventory/:id", delete(api_inv_delete))
        .route("/api/table-state", get(api_table_get).post(api_table_post))
        .route("/api/export/jobs.csv", get(api_export_jobs))
        .route("/api/export/inventory.csv", get(api_export_inventory))
        .route("/api/export/hinge/:id.csv", get(api_export_hinge))
        .route("/api/chat", get(api_chat_get).post(api_chat_post))
        .route("/api/chat/read", post(api_chat_read))
        .route("/api/jobs/:id/incident", post(api_job_incident))
        .route("/api/analytics", get(api_analytics))
        .route("/api/telemetry/ping", post(api_telemetry_ping))

        .with_state(state);

    if let Ok(listener) = tokio::net::TcpListener::bind("127.0.0.1:8080").await {
        println!("Thermo.TS Rust Server running at http://127.0.0.1:8080");
        let _ = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await;
    }
}

fn main() {
    std::thread::spawn(|| {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(run_axum_server());
    });

    for _ in 0..30 {
        if std::net::TcpStream::connect("127.0.0.1:8080").is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Thermo.TS — Workshop Control")
        .with_inner_size(LogicalSize::new(1400.0, 880.0))
        .build(&event_loop)
        .unwrap();

    let _webview = WebViewBuilder::new()
        .with_url("http://127.0.0.1:8080")
        .build(&window)
        .unwrap();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let TaoEvent::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    });
}
