use crate::state::{ct_eq, move_file_safe, AppState, HistoryEntry, ReceivedFile, TransferProgress};
use crate::util::{format_bytes, sanitize_filename, unique_dest_path};
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket};
use axum::extract::{DefaultBodyLimit, Path, Query, State, WebSocketUpgrade};
use axum::http::header::{AUTHORIZATION, CONTENT_DISPOSITION, CONTENT_LENGTH, CONTENT_TYPE, COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Json, Response};
use axum::routing::{get, post};
use axum::Router;
use chrono::Local;
use futures_util::{SinkExt, StreamExt};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tokio::io::AsyncWriteExt;
use tokio_util::io::ReaderStream;

const INDEX_HTML: &str = include_str!("../assets/index.html");
const MANIFEST_JSON: &str = include_str!("../assets/manifest.json");
const SW_JS: &str = include_str!("../assets/sw.js");
const ICON_SVG: &str = include_str!("../assets/icon.svg");

#[derive(Deserialize)]
struct PairRequest {
    pin: Option<String>,
    qr_token: Option<String>,
    device_label: Option<String>,
}

#[derive(Serialize)]
struct PairResponse {
    token: String,
    device_name: String,
}

#[derive(Deserialize)]
struct TextRequest {
    text: String,
}

#[derive(Deserialize)]
struct TokenQuery {
    token: Option<String>,
    name: Option<String>,
    size: Option<u64>,
    device: Option<String>,
}

pub async fn bind_with_retry(
    port: u16,
    attempts: usize,
    delay_ms: u64,
) -> std::io::Result<(SocketAddr, tokio::net::TcpListener)> {
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let tries = attempts.max(1);
    for attempt in 0..tries {
        match tokio::net::TcpListener::bind(addr).await {
            Ok(listener) => {
                let bound = listener.local_addr()?;
                return Ok((bound, listener));
            }
            Err(e) if attempt + 1 < tries && e.kind() == std::io::ErrorKind::AddrInUse => {
                tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
            }
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AddrInUse,
        format!("Port {port} busy"),
    ))
}

fn sanitize_device_label(raw: Option<&str>) -> String {
    let cleaned: String = raw
        .unwrap_or("Phone")
        .chars()
        .filter(|c| !c.is_control())
        .take(48)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "Phone".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Returns free disk bytes available for `dir` on Windows (None on non-Windows or query failure).
fn available_disk_bytes(dir: &std::path::Path) -> Option<u64> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDiskFreeSpaceExW(
                lp_directory_name: *const u16,
                lp_free_bytes_available_to_caller: *mut u64,
                lp_total_number_of_bytes: *mut u64,
                lp_total_number_of_free_bytes: *mut u64,
            ) -> i32;
        }
        let wide: Vec<u16> = dir
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut avail = 0u64;
        let mut total = 0u64;
        let mut free = 0u64;
        let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free) };
        if ok != 0 {
            return Some(avail);
        }
        None
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        None
    }
}

pub fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(serve_index))
        .route("/manifest.json", get(serve_manifest))
        .route("/sw.js", get(serve_sw))
        .route("/icon.svg", get(serve_icon))
        .route("/api/health", get(health))
        .route(
            "/api/pair",
            post(pair_device).layer(DefaultBodyLimit::max(64 * 1024)),
        )
        .route("/api/state", get(get_state))
        .route(
            "/api/text",
            post(post_text).layer(DefaultBodyLimit::max(2 * 1024 * 1024)),
        )
        .route(
            "/api/upload-raw",
            post(upload_raw).layer(DefaultBodyLimit::disable()),
        )
        .route("/api/download/{id}", get(download_file))
        .route("/api/ws", get(ws_handler))
        .with_state(state)
}

fn cleanup_stale_part_files(downloads_dir: &std::path::Path) {
    if let Ok(entries) = std::fs::read_dir(downloads_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(".orbitaldrop_") && name.ends_with(".part") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

pub async fn run_server(state: Arc<AppState>) {
    let (port, dl_dir) = {
        let cfg = state.config.read().expect("config");
        (cfg.port, cfg.downloads_dir.clone())
    };
    cleanup_stale_part_files(&dl_dir);
    let staging_dir = state.staging_dir();
    cleanup_stale_part_files(&staging_dir);
    state.load_or_migrate_staging();
    let app = build_router(state.clone());

    match bind_with_retry(port, 8, 250).await {
        Ok((bound_addr, listener)) => {
            state.set_server_listening(bound_addr.port());
            if let Err(e) = axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            {
                state.set_server_failed(format!("Server error on port {port}: {e}"));
            }
        }
        Err(e) => {
            state.set_server_failed(format!("Port {port} unavailable: {e}"));
        }
    }
}

async fn serve_index() -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn serve_manifest() -> impl IntoResponse {
    ([(CONTENT_TYPE, "application/manifest+json")], MANIFEST_JSON)
}

async fn serve_sw() -> impl IntoResponse {
    ([(CONTENT_TYPE, "application/javascript")], SW_JS)
}

async fn serve_icon() -> impl IntoResponse {
    ([(CONTENT_TYPE, "image/svg+xml")], ICON_SVG)
}

async fn health(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let cfg = state.config.read().expect("config");
    Json(serde_json::json!({
        "app": "OrbitalDrop",
        "legacy_app": "SendMe",
        "version": env!("CARGO_PKG_VERSION"),
        "protocol": "sendme/1",
        "device_name": cfg.device_name,
        "port": cfg.port
    }))
}

async fn pair_device(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<SocketAddr>,
    Json(req): Json<PairRequest>,
) -> Response {
    let peer_ip = addr.ip();
    if let Some(wait_secs) = state.check_pair_cooldown(peer_ip) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            format!("Too many failed attempts. Retry in {wait_secs}s"),
        )
            .into_response();
    }

    let label = sanitize_device_label(req.device_label.as_deref());
    let new_token = {
        let mut cfg = state.config.write().expect("config");
        let pin_ok = req
            .pin
            .as_deref()
            .map(|p| ct_eq(p.trim(), &cfg.pairing_pin))
            .unwrap_or(false);
        let qr_ok = req
            .qr_token
            .as_deref()
            .map(|t| !t.is_empty() && ct_eq(t, &cfg.qr_token))
            .unwrap_or(false);

        if !pin_ok && !qr_ok {
            drop(cfg);
            state.record_pair_failure(peer_ip);
            return (StatusCode::UNAUTHORIZED, "Invalid PIN or QR token").into_response();
        }

        state.clear_pair_failures(peer_ip);
        let tok = uuid::Uuid::new_v4().to_string();
        cfg.paired_tokens.insert(tok.clone());
        if !cfg.paired_device_labels.iter().any(|l| l == &label) {
            cfg.paired_device_labels.push(label.clone());
        }
        let _ = cfg.save();
        tok
    };

    state.log(format!("Paired new device: {label}"));
    let device_name = state.config.read().expect("config").device_name.clone();

    let cookie = format!("sendme_token={new_token}; Path=/; SameSite=Lax; Max-Age=31536000");
    (
        StatusCode::OK,
        [(SET_COOKIE, cookie)],
        Json(PairResponse {
            token: new_token,
            device_name,
        }),
    )
        .into_response()
}

fn extract_token(headers: &HeaderMap, query: Option<&TokenQuery>) -> Option<String> {
    if let Some(auth) = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(tok) = auth.strip_prefix("Bearer ") {
            return Some(tok.trim().to_string());
        }
    }
    if let Some(q) = query {
        if let Some(tok) = &q.token {
            if !tok.is_empty() {
                return Some(tok.clone());
            }
        }
    }
    if let Some(cookie_hdr) = headers.get(COOKIE).and_then(|v| v.to_str().ok()) {
        for part in cookie_hdr.split(';') {
            let trimmed = part.trim();
            if let Some(val) = trimmed.strip_prefix("sendme_token=") {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn require_auth(
    state: &AppState,
    headers: &HeaderMap,
    query: Option<&TokenQuery>,
) -> Result<(), Response> {
    let tok = extract_token(headers, query).unwrap_or_default();
    if state.is_valid_token(&tok) {
        Ok(())
    } else {
        Err((StatusCode::UNAUTHORIZED, "Unauthorized").into_response())
    }
}

async fn get_state(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<TokenQuery>,
) -> Response {
    if let Err(resp) = require_auth(&state, &headers, Some(&q)) {
        return resp;
    }
    Json(state.snapshot()).into_response()
}

async fn post_text(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<TokenQuery>,
    Json(req): Json<TextRequest>,
) -> Response {
    if let Err(resp) = require_auth(&state, &headers, Some(&q)) {
        return resp;
    }
    let header_dev = headers.get("x-device-label").and_then(|v| v.to_str().ok());
    let sender = state.resolve_source_device(header_dev.or(q.device.as_deref()), &addr.ip().to_string());
    state.add_text(&sender, req.text);
    StatusCode::OK.into_response()
}

struct UploadPartGuard {
    part_path: std::path::PathBuf,
    transfer_id: String,
    state: Arc<AppState>,
    committed: bool,
}

impl Drop for UploadPartGuard {
    fn drop(&mut self) {
        if !self.committed {
            let _ = std::fs::remove_file(&self.part_path);
            self.state.finish_transfer(&self.transfer_id);
        }
    }
}

async fn upload_raw(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(q): Query<TokenQuery>,
    body: Body,
) -> Response {
    if let Err(resp) = require_auth(&state, &headers, Some(&q)) {
        return resp;
    }

    let Ok(_upload_permit) = Arc::clone(&state.upload_sem).try_acquire_owned() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "Too many concurrent uploads. Try again shortly.",
        )
            .into_response();
    };

    let raw_name = q.name.as_deref().unwrap_or("upload.bin");
    let safe_name = sanitize_filename(raw_name);
    let header_len = headers
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok());
    let expected_size = q.size.or(header_len);
    let total_bytes = expected_size.unwrap_or(0);
    let (downloads_dir, auto_accept) = {
        let cfg = state.config.read().expect("config");
        (cfg.downloads_dir.clone(), cfg.auto_accept)
    };
    if let Err(e) = tokio::fs::create_dir_all(&downloads_dir).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Failed to prepare Drop Bay: {e}"),
        )
            .into_response();
    }
    // Fail fast before allocating disk blocks when free space cannot safely fit the payload + 16 MiB headroom.
    if total_bytes > 0 {
        if let Some(free) = available_disk_bytes(&downloads_dir) {
            let needed = total_bytes.saturating_add(16 * 1024 * 1024);
            if free < needed {
                return (
                    StatusCode::INSUFFICIENT_STORAGE,
                    format!(
                        "Insufficient disk space: need {}, only {} free",
                        format_bytes(needed),
                        format_bytes(free)
                    ),
                )
                    .into_response();
            }
        }
    }

    let target_dir = if auto_accept {
        downloads_dir.clone()
    } else {
        let pending = state.staging_dir();
        if let Err(e) = tokio::fs::create_dir_all(&pending).await {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to prepare staging bay: {e}"),
            )
                .into_response();
        }
        pending
    };
    let transfer_id = uuid::Uuid::new_v4().to_string();
    // Stage `.part` inside the target directory so the post-upload rename stays atomic on the same volume.
    let part_path = target_dir.join(format!(".orbitaldrop_{transfer_id}.part"));
    let file = match tokio::fs::File::create(&part_path).await {
        Ok(f) => f,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Failed to create destination file: {e}"),
            )
                .into_response();
        }
    };

    let mut guard = UploadPartGuard {
        part_path: part_path.clone(),
        transfer_id: transfer_id.clone(),
        state: Arc::clone(&state),
        committed: false,
    };

    let header_dev = headers.get("x-device-label").and_then(|v| v.to_str().ok());
    let source_device =
        state.resolve_source_device(header_dev.or(q.device.as_deref()), &addr.ip().to_string());

    let mut writer = tokio::io::BufWriter::with_capacity(256 * 1024, file);
    let mut hasher = Sha256::new();
    let mut stream = body.into_data_stream();
    let mut bytes_done = 0u64;
    let started_at = std::time::Instant::now();
    let mut last_notify = std::time::Instant::now();

    state.upsert_transfer(TransferProgress {
        id: transfer_id.clone(),
        direction: "upload".to_string(),
        name: safe_name.clone(),
        bytes_done: 0,
        total_bytes,
        bytes_per_sec: 0.0,
        eta_secs: None,
    });

    while let Some(chunk_res) = stream.next().await {
        let Ok(chunk) = chunk_res else {
            drop(writer);
            return (StatusCode::BAD_REQUEST, "Upload stream interrupted").into_response();
        };
        if let Err(e) = writer.write_all(&chunk).await {
            drop(writer);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Disk write error: {e}"),
            )
                .into_response();
        }
        hasher.update(&chunk);
        bytes_done += chunk.len() as u64;
        if last_notify.elapsed().as_millis() >= 90 {
            let elapsed = started_at.elapsed().as_secs_f32().max(0.05);
            let bps = bytes_done as f32 / elapsed;
            let eta = if total_bytes > bytes_done && bps > 1.0 {
                Some(((total_bytes - bytes_done) as f32 / bps).ceil() as u64)
            } else {
                None
            };
            state.upsert_transfer(TransferProgress {
                id: transfer_id.clone(),
                direction: "upload".to_string(),
                name: safe_name.clone(),
                bytes_done,
                total_bytes: total_bytes.max(bytes_done),
                bytes_per_sec: bps,
                eta_secs: eta,
            });
            last_notify = std::time::Instant::now();
        }
    }

    if let Err(e) = writer.flush().await {
        drop(writer);
        return (StatusCode::INTERNAL_SERVER_ERROR, format!("Flush error: {e}")).into_response();
    }
    let inner_file = writer.into_inner();
    if let Err(e) = inner_file.sync_all().await {
        drop(inner_file);
        return (StatusCode::INTERNAL_SERVER_ERROR, format!("Sync error: {e}")).into_response();
    }
    drop(inner_file);

    if let Some(expected) = expected_size {
        if expected > 0 && bytes_done != expected {
            return (
                StatusCode::BAD_REQUEST,
                format!("Truncated upload: expected {expected} bytes, received {bytes_done}"),
            )
                .into_response();
        }
    }

    // Reserve a collision-free final filename atomically before renaming out of the staging file.
    let final_path = {
        let _lock = state.dest_lock.lock().expect("dest lock");
        let dest = unique_dest_path(&target_dir, &safe_name);
        if let Err(e) = move_file_safe(&part_path, &dest) {
            return (StatusCode::INTERNAL_SERVER_ERROR, format!("Rename error: {e}"))
                .into_response();
        }
        dest
    };
    guard.committed = true;

    let hash_hex: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let final_name = final_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&safe_name)
        .to_string();

    let total_elapsed = started_at.elapsed().as_secs_f32().max(0.01);
    let final_rate = if bytes_done > 0 {
        Some(bytes_done as f32 / total_elapsed)
    } else {
        None
    };

    let received_at = Local::now().format("%H:%M:%S").to_string();
    {
        let mut recv = state.received_files.write().expect("received");
        recv.insert(
            0,
            ReceivedFile {
                id: transfer_id.clone(),
                name: final_name.clone(),
                size: bytes_done,
                sha256: hash_hex.clone(),
                saved_path: final_path.display().to_string(),
                from_ip: addr.ip().to_string(),
                source_device: source_device.clone(),
                received_at: received_at.clone(),
                pending_approval: !auto_accept,
            },
        );
        recv.truncate(100);
    }
    if auto_accept {
        state.push_history(HistoryEntry {
            id: transfer_id.clone(),
            direction: "rx".to_string(),
            name: final_name.clone(),
            size: bytes_done,
            peer: source_device.clone(),
            saved_path: Some(final_path.display().to_string()),
            at: received_at,
        });
    }

    state.record_received_pulse(final_rate);
    state.log(format!(
        "{} '{}' ({}) from {}",
        if auto_accept { "Captured" } else { "Held for approval" },
        final_name,
        format_bytes(bytes_done),
        source_device
    ));
    state.finish_transfer(&transfer_id);

    Json(serde_json::json!({
        "ok": true,
        "name": final_name,
        "bytes": bytes_done,
        "sha256": hash_hex,
        "pending_approval": !auto_accept
    }))
    .into_response()
}

async fn download_file(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(q): Query<TokenQuery>,
) -> Response {
    if let Err(resp) = require_auth(&state, &headers, Some(&q)) {
        return resp;
    }

    let target = {
        let list = state.offered_files.read().expect("offered");
        list.iter().find(|f| f.id == id).cloned()
    };
    let Some(shared) = target else {
        return (StatusCode::NOT_FOUND, "File no longer offered").into_response();
    };

    let file = match tokio::fs::File::open(&shared.path).await {
        Ok(f) => f,
        Err(e) => {
            return (StatusCode::NOT_FOUND, format!("Cannot open file: {e}")).into_response();
        }
    };
    let meta = match file.metadata().await {
        Ok(m) if m.is_file() => m,
        Ok(_) => {
            return (StatusCode::BAD_REQUEST, "Target path is not a file").into_response();
        }
        Err(e) => {
            return (StatusCode::NOT_FOUND, format!("Cannot read metadata: {e}")).into_response();
        }
    };
    let live_size = meta.len();
    let mtime_epoch = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs());

    let encoded = utf8_percent_encode(&shared.name, NON_ALPHANUMERIC).to_string();
    let disp = format!("attachment; filename*=UTF-8''{encoded}");
    let mime = mime_guess::from_path(&shared.path)
        .first_or_octet_stream()
        .to_string();

    state.log(format!(
        "Target started retrieving '{}' ({})",
        shared.name,
        format_bytes(live_size)
    ));

    let transfer_id = uuid::Uuid::new_v4().to_string();
    let stream = TrackedDownloadStream {
        inner: ReaderStream::with_capacity(file, 256 * 1024),
        state: Arc::clone(&state),
        transfer_id,
        file_id: shared.id.clone(),
        file_name: shared.name.clone(),
        total_bytes: live_size,
        bytes_sent: 0,
        started_at: std::time::Instant::now(),
        last_notify: std::time::Instant::now(),
        completed: false,
    };
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, mime)
        .header(CONTENT_LENGTH, live_size.to_string())
        .header(CONTENT_DISPOSITION, disp);
    if let Some(secs) = mtime_epoch {
        builder = builder.header("x-file-mtime", secs.to_string());
    }
    builder
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

async fn ws_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<TokenQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    if let Err(resp) = require_auth(&state, &headers, Some(&q)) {
        return resp;
    }
    let Ok(permit) = Arc::clone(&state.ws_sem).try_acquire_owned() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "Too many live WebSocket clients",
        )
            .into_response();
    };
    if let Some(dev) = q.device.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let safe_dev = sanitize_device_label(Some(dev));
        if let Ok(mut cfg) = state.config.write() {
            if !cfg.paired_device_labels.iter().any(|l| l == &safe_dev) {
                cfg.paired_device_labels.retain(|l| l != "Android Phone");
                cfg.paired_device_labels.push(safe_dev);
                let _ = cfg.save();
            }
        }
    }
    ws.on_upgrade(move |socket| async move {
        let _permit = permit;
        handle_ws(state, socket).await;
    })
}

async fn handle_ws(state: Arc<AppState>, socket: WebSocket) {
    state.ws_clients.fetch_add(1, Ordering::Relaxed);
    state.trigger_repaint();

    let (mut sender, mut receiver) = socket.split();
    let mut rx = state.ws_tx.subscribe();

    let send_task = tokio::spawn(async move {
        let mut heartbeat = tokio::time::interval(std::time::Duration::from_secs(10));
        heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        // Consume immediate first tick
        heartbeat.tick().await;
        loop {
            tokio::select! {
                ev_res = rx.recv() => {
                    match ev_res {
                        Ok(ev) => {
                            if let Ok(json) = serde_json::to_string(&ev) {
                                if sender.send(Message::Text(json.into())).await.is_err() {
                                    break;
                                }
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            let _ = sender.send(Message::Text("{\"type\":\"state_changed\"}".into())).await;
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
                _ = heartbeat.tick() => {
                    if sender.send(Message::Ping(Vec::new().into())).await.is_err() {
                        break;
                    }
                }
            }
        }
    });

    while let Some(Ok(msg)) = receiver.next().await {
        if matches!(msg, Message::Close(_)) {
            break;
        }
    }

    send_task.abort();
    state.ws_clients.fetch_sub(1, Ordering::Relaxed);
    state.trigger_repaint();
}

struct TrackedDownloadStream<S> {
    inner: S,
    state: Arc<AppState>,
    transfer_id: String,
    file_id: String,
    file_name: String,
    total_bytes: u64,
    bytes_sent: u64,
    started_at: std::time::Instant,
    last_notify: std::time::Instant,
    completed: bool,
}

impl<S, B> futures_util::Stream for TrackedDownloadStream<S>
where
    S: futures_util::Stream<Item = Result<B, std::io::Error>> + Unpin,
    B: AsRef<[u8]>,
{
    type Item = Result<B, std::io::Error>;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        let next = std::pin::Pin::new(&mut self.inner).poll_next(cx);
        match &next {
            std::task::Poll::Ready(Some(Ok(chunk))) => {
                self.bytes_sent += chunk.as_ref().len() as u64;
                if self.last_notify.elapsed().as_millis() >= 100 {
                    let elapsed = self.started_at.elapsed().as_secs_f32().max(0.05);
                    let bps = self.bytes_sent as f32 / elapsed;
                    let eta = if self.total_bytes > self.bytes_sent && bps > 1.0 {
                        Some(((self.total_bytes - self.bytes_sent) as f32 / bps).ceil() as u64)
                    } else {
                        None
                    };
                    let tp = TransferProgress {
                        id: self.transfer_id.clone(),
                        direction: "download".to_string(),
                        name: self.file_name.clone(),
                        bytes_done: self.bytes_sent,
                        total_bytes: self.total_bytes,
                        bytes_per_sec: bps,
                        eta_secs: eta,
                    };
                    self.state.upsert_transfer(tp);
                    self.last_notify = std::time::Instant::now();
                }
            }
            std::task::Poll::Ready(None) => {
                if !self.completed {
                    self.completed = true;
                    let name = self.file_name.clone();
                    let fid = self.file_id.clone();
                    let sent = self.bytes_sent;
                    let tid = self.transfer_id.clone();
                    self.state.record_sent_file(&fid, name, sent);
                    self.state.finish_transfer(&tid);
                }
            }
            _ => {}
        }
        next
    }
}

impl<S> Drop for TrackedDownloadStream<S> {
    fn drop(&mut self) {
        if !self.completed {
            self.state.finish_transfer(&self.transfer_id);
        }
    }
}

#[allow(dead_code)]
fn _keep_hashmap_import(_m: HashMap<String, String>) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AppConfig;
    use std::collections::HashSet;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn test_config_in(dir: std::path::PathBuf, port: u16) -> AppConfig {
        let mut tokens = HashSet::new();
        tokens.insert("valid-tok".to_string());
        AppConfig {
            device_name: "TERRA-01".to_string(),
            port,
            downloads_dir: dir,
            pairing_pin: "123456".to_string(),
            qr_token: "test-qr".to_string(),
            paired_tokens: tokens,
            preferred_ip: None,
            theme_dark: true,
            paired_device_labels: vec!["LUNA-1".to_string()],
            auto_accept: true,
            auto_switch_retrieve: true,
            auto_clear_done: true,
            auto_copy_notes: false,
            launch_on_login: false,
            ble_beacon_enabled: false,
        }
    }

    async fn spawn_test_server() -> (SocketAddr, Arc<AppState>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("od_srv_{}", uuid::Uuid::new_v4()));
        let staging = dir.join("_staging");
        let hist = dir.join("_history.json");
        std::fs::create_dir_all(&dir).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let state = AppState::new_isolated(test_config_in(dir.clone(), addr.port()), staging, hist);
        let app = build_router(state.clone());
        tokio::spawn(async move {
            let _ = axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await;
        });
        (addr, state, dir)
    }

    async fn raw_http(addr: SocketAddr, req: &[u8]) -> String {
        let mut sock = tokio::net::TcpStream::connect(addr).await.unwrap();
        sock.write_all(req).await.unwrap();
        let mut buf = Vec::new();
        let _ = sock.read_to_end(&mut buf).await;
        String::from_utf8_lossy(&buf).into_owned()
    }

    #[tokio::test]
    async fn bind_failure_records_error_instead_of_claiming_ready() {
        let occupied = tokio::net::TcpListener::bind("0.0.0.0:0")
            .await
            .expect("ephemeral bind");
        let port = occupied.local_addr().expect("addr").port();
        let state = AppState::new(test_config_in(
            std::env::temp_dir().join("od_bind_fail"),
            port,
        ));

        let res = bind_with_retry(port, 2, 15).await;
        assert!(res.is_err());
        state.set_server_failed(format!("Port {port} unavailable"));
        assert!(!state.is_server_listening());
        assert!(state.server_error_message().is_some());
        drop(occupied);
    }

    #[tokio::test]
    async fn bind_with_retry_recovers_when_port_frees() {
        let occupied = tokio::net::TcpListener::bind("0.0.0.0:0")
            .await
            .expect("ephemeral bind");
        let port = occupied.local_addr().expect("addr").port();

        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(60)).await;
            drop(occupied);
        });

        let (bound, listener) = bind_with_retry(port, 10, 30)
            .await
            .expect("should recover once port is freed");
        assert_eq!(bound.port(), port);
        drop(listener);
    }

    #[tokio::test]
    async fn health_advertises_orbitaldrop_and_legacy_protocol() {
        let (addr, _, dir) = spawn_test_server().await;
        let resp = raw_http(
            addr,
            b"GET /api/health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(resp.contains("200 OK"), "{resp}");
        assert!(resp.contains("\"app\":\"OrbitalDrop\""), "{resp}");
        assert!(resp.contains("\"protocol\":\"sendme/1\""), "{resp}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn upload_rejects_unauthorized_and_cleans_truncated_part_files() {
        let (addr, state, dir) = spawn_test_server().await;

        let unauth = raw_http(
            addr,
            b"POST /api/upload-raw?name=secret.txt&size=5 HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
        )
        .await;
        assert!(unauth.contains("401 Unauthorized"), "{unauth}");

        // Declared size=100 but only 5 bytes delivered -> 400 and ZERO .part leftovers.
        let trunc = raw_http(
            addr,
            b"POST /api/upload-raw?name=cut.bin&size=100 HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer valid-tok\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
        )
        .await;
        assert!(trunc.contains("400 Bad Request"), "{trunc}");
        let entries: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert!(entries.is_empty(), "expected zero leftover files, got {entries:?}");
        assert!(state.active_transfers.read().unwrap().is_empty());

        // Abrupt TCP drop mid-upload without finishing Content-Length -> RAII removes .part.
        {
            let mut sock = tokio::net::TcpStream::connect(addr).await.unwrap();
            sock.write_all(
                b"POST /api/upload-raw?name=dropped.bin&size=50000 HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer valid-tok\r\nContent-Length: 50000\r\n\r\npartial_payload",
            )
            .await
            .unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(60)).await;
            drop(sock);
        }
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        let entries_after_drop: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert!(
            entries_after_drop.is_empty(),
            "expected RAII cleanup of .part, got {entries_after_drop:?}"
        );
        assert!(state.active_transfers.read().unwrap().is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn upload_handles_zero_byte_extensionless_traversal_and_concurrent_collisions() {
        let (addr, state, dir) = spawn_test_server().await;

        let zero = raw_http(
            addr,
            b"POST /api/upload-raw?name=empty_doc&size=0 HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer valid-tok\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        )
        .await;
        assert!(zero.contains("200 OK"), "{zero}");
        assert!(dir.join("empty_doc").exists());

        let trav = raw_http(
            addr,
            b"POST /api/upload-raw?name=..%2F..%2Fevi%3Al.txt&size=3 HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer valid-tok\r\nContent-Length: 3\r\nConnection: close\r\n\r\nabc",
        )
        .await;
        assert!(trav.contains("200 OK"), "{trav}");
        assert!(dir.join("evi_l.txt").exists());

        // 4 concurrent uploads of the exact same filename must all succeed with distinct contents.
        let mut tasks = Vec::new();
        for i in 0..4u8 {
            let body = vec![b'A' + i; 16 * 1024];
            tasks.push(tokio::spawn(async move {
                let mut req = format!(
                    "POST /api/upload-raw?name=same.bin&size={} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer valid-tok\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len(),
                    body.len()
                )
                .into_bytes();
                req.extend_from_slice(&body);
                raw_http(addr, &req).await
            }));
        }
        for t in tasks {
            let res = t.await.unwrap();
            assert!(res.contains("200 OK"), "{res}");
        }
        let same_files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with("same"))
            .collect();
        assert_eq!(same_files.len(), 4, "expected 4 distinct files, got {same_files:?}");
        for f in same_files {
            let bytes = std::fs::read(f.path()).unwrap();
            assert_eq!(bytes.len(), 16 * 1024);
            assert!(bytes.iter().all(|&b| b == bytes[0]));
        }
        assert!(state.received_files.read().unwrap().len() == 6);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn download_uses_live_file_size_and_returns_404_when_missing() {
        let (addr, state, dir) = spawn_test_server().await;
        let src = dir.join("payload.txt");
        std::fs::write(&src, b"short").unwrap();

        state.add_offered_files(vec![src.clone()]);
        let id = state.offered_files.read().unwrap()[0].id.clone();

        // Grow file after staging to verify Content-Length uses live disk metadata.
        std::fs::write(&src, b"much longer updated payload").unwrap();
        let ok_resp = raw_http(
            addr,
            format!(
                "GET /api/download/{id} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer valid-tok\r\nConnection: close\r\n\r\n"
            )
            .as_bytes(),
        )
        .await;
        assert!(ok_resp.contains("200 OK"), "{ok_resp}");
        assert!(ok_resp.contains("content-length: 27") || ok_resp.contains("Content-Length: 27"), "{ok_resp}");
        assert!(ok_resp.to_ascii_lowercase().contains("x-file-mtime:"), "{ok_resp}");
        assert!(ok_resp.ends_with("much longer updated payload"), "{ok_resp}");

        // Delete file before download -> clean 404, no hang/panic.
        std::fs::remove_file(&src).unwrap();
        let missing_resp = raw_http(
            addr,
            format!(
                "GET /api/download/{id} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer valid-tok\r\nConnection: close\r\n\r\n"
            )
            .as_bytes(),
        )
        .await;
        assert!(missing_resp.contains("404 Not Found"), "{missing_resp}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn auto_accept_off_holds_payload_until_approved_or_rejected() {
        let (addr, state, dir) = spawn_test_server().await;
        state.config.write().unwrap().auto_accept = false;

        let resp = raw_http(
            addr,
            b"POST /api/upload-raw?name=hold.txt&size=5 HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer valid-tok\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello",
        )
        .await;
        assert!(resp.contains("200 OK"), "{resp}");
        assert!(resp.contains("\"pending_approval\":true"), "{resp}");
        assert!(!dir.join("hold.txt").exists(), "should stay quarantined until approved");

        let id = state.received_files.read().unwrap()[0].id.clone();
        assert!(state.received_files.read().unwrap()[0].pending_approval);
        let accepted = state.approve_pending_file(&id).expect("approve succeeds");
        assert_eq!(accepted, "hold.txt");
        assert!(dir.join("hold.txt").exists(), "approved file must move into drop bay");
        assert!(!state.received_files.read().unwrap()[0].pending_approval);

        // Second upload rejected cleanly removes quarantined file.
        let _ = raw_http(
            addr,
            b"POST /api/upload-raw?name=drop.txt&size=3 HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer valid-tok\r\nContent-Length: 3\r\nConnection: close\r\n\r\nbye",
        )
        .await;
        let id2 = state.received_files.read().unwrap()[0].id.clone();
        state.reject_pending_file(&id2);
        assert!(!dir.join("drop.txt").exists());
        assert!(!dir.join("_staging").join("drop.txt").exists());
        assert!(!dir.join(".pending").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn startup_cleanup_removes_only_stale_part_files() {
        let dir = std::env::temp_dir().join(format!("od_clean_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let part = dir.join(".orbitaldrop_abc123.part");
        let real = dir.join("keep_me.txt");
        std::fs::write(&part, b"partial").unwrap();
        std::fs::write(&real, b"keep").unwrap();
        cleanup_stale_part_files(&dir);
        assert!(!part.exists());
        assert!(real.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn pair_rate_limits_and_caps_json_body_size() {
        let (addr, _state, dir) = spawn_test_server().await;
        // 5 invalid attempts -> 401, 6th attempt -> 429 Too Many Requests.
        let bad_body = r#"{"pin":"000000","device_label":"Probe"}"#;
        let bad_req = format!(
            "POST /api/pair HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{bad_body}",
            bad_body.len()
        );
        for _ in 0..5 {
            let r = raw_http(addr, bad_req.as_bytes()).await;
            assert!(r.contains("401 Unauthorized"), "{r}");
        }
        let locked = raw_http(addr, bad_req.as_bytes()).await;
        assert!(locked.contains("429 Too Many Requests"), "{locked}");

        // Oversized JSON body on /api/pair (>64 KB) is rejected with 413 Payload Too Large.
        let huge = format!(r#"{{"pin":"123456","device_label":"{}"}}"#, "x".repeat(80 * 1024));
        let huge_req = format!(
            "POST /api/pair HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{huge}",
            huge.len()
        );
        let r413 = raw_http(addr, huge_req.as_bytes()).await;
        assert!(r413.contains("413 Payload Too Large"), "{r413}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ct_eq_matches_and_rejects_correctly() {
        assert!(ct_eq("847291", "847291"));
        assert!(!ct_eq("847291", "847290"));
        assert!(!ct_eq("847291", "84729"));
        assert!(ct_eq("", ""));
    }
}
