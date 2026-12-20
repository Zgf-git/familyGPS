use std::sync::Arc;

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Query, State,
    },
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::{
    alerts::AlertManager,
    config::AppConfig,
    coord::gcj02_to_wgs84,
    db::{AlertRecord, Database, GeofenceConfig, LocationInput, LocationRecord},
};

pub struct AppState {
    pub config: AppConfig,
    pub db: Database,
    pub alerts: AlertManager,
    pub tx: broadcast::Sender<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum ReportPayload {
    Single(LocationInput),
    Batch { points: Vec<LocationInput> },
}

#[derive(Serialize)]
pub struct LatestResponse {
    pub latest: Option<LocationRecord>,
    pub geofence: GeofenceConfig,
    pub distance_from_home_m: Option<f64>,
    pub in_safe_zone: Option<bool>,
    pub online: bool,
    pub offline_seconds: Option<i64>,
    pub recent_alerts: Vec<AlertRecord>,
    pub server_time: i64,
}

#[derive(Deserialize)]
pub struct TrackQuery {
    pub date: Option<String>,
}

#[derive(Deserialize)]
pub struct TokenQuery {
    pub token: Option<String>,
}

#[derive(Deserialize)]
pub struct UpdateGeofenceRequest {
    pub home_lat: f64,
    pub home_lng: f64,
    /// 如果前端是从高德/GCJ-02 地图选点，传 coord_type="gcj02" 会自动转成 WGS-84 保存
    #[serde(default)]
    pub coord_type: Option<String>,
    pub safe_radius_m: f64,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

fn extract_bearer(headers: &HeaderMap) -> Option<&str> {
    if let Some(val) = headers.get("authorization").and_then(|v| v.to_str().ok()) {
        if let Some(stripped) = val.strip_prefix("Bearer ") {
            return Some(stripped.trim());
        }
        return Some(val.trim());
    }
    if let Some(val) = headers.get("x-token").and_then(|v| v.to_str().ok()) {
        return Some(val.trim());
    }
    None
}

fn verify_device(headers: &HeaderMap, state: &AppState) -> bool {
    extract_bearer(headers)
        .map(|t| t == state.config.device_token)
        .unwrap_or(false)
}

fn verify_viewer(headers: &HeaderMap, query_token: Option<&str>, state: &AppState) -> bool {
    let token = extract_bearer(headers).or(query_token);
    token
        .map(|t| t == state.config.viewer_token)
        .unwrap_or(false)
}

pub async fn health() -> impl IntoResponse {
    Json(serde_json::json!({
        "status": "ok",
        "server_time": Utc::now().timestamp()
    }))
}

pub async fn report_location(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(payload): Json<ReportPayload>,
) -> impl IntoResponse {
    if !verify_device(&headers, &state) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "invalid device token" })),
        );
    }

    let points = match payload {
        ReportPayload::Single(p) => vec![p],
        ReportPayload::Batch { points } => points,
    };

    if points.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "empty points" })),
        );
    }

    let mut latest_inserted: Option<LocationRecord> = None;
    for pt in &points {
        if !(-90.0..=90.0).contains(&pt.lat) || !(-180.0..=180.0).contains(&pt.lng) {
            continue;
        }
        match state.db.insert_location(pt) {
            Ok(rec) => {
                if latest_inserted
                    .as_ref()
                    .map(|cur| rec.recorded_at >= cur.recorded_at)
                    .unwrap_or(true)
                {
                    latest_inserted = Some(rec);
                }
            }
            Err(err) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": err.to_string() })),
                );
            }
        }
    }

    if let Some(latest) = latest_inserted {
        let new_alerts = state
            .alerts
            .check_location_alerts(&state.db, &latest, state.config.low_battery_threshold)
            .await;

        let (dist, in_safe) = state
            .db
            .distance_from_home(&latest)
            .map(|(d, s)| (Some(d), Some(s)))
            .unwrap_or((None, None));

        let ws_msg = serde_json::json!({
            "type": "location_update",
            "location": latest,
            "distance_from_home_m": dist,
            "in_safe_zone": in_safe,
            "new_alerts": new_alerts,
            "server_time": Utc::now().timestamp()
        });
        let _ = state.tx.send(ws_msg.to_string());
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "saved": points.len()
        })),
    )
}

pub async fn get_latest(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<TokenQuery>,
) -> impl IntoResponse {
    if !verify_viewer(&headers, q.token.as_deref(), &state) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "unauthorized" })),
        )
            .into_response();
    }

    let latest = match state.db.get_latest_location() {
        Ok(v) => v,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };
    let geofence = match state.db.get_geofence() {
        Ok(v) => v,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": e.to_string() })),
            )
                .into_response();
        }
    };
    let recent_alerts = state.db.get_recent_alerts(20).unwrap_or_default();
    let now = Utc::now().timestamp();

    let (distance_from_home_m, in_safe_zone, online, offline_seconds) = match &latest {
        Some(loc) => {
            let (d, s) = state
                .db
                .distance_from_home(loc)
                .map(|(d, s)| (Some(d), Some(s)))
                .unwrap_or((None, None));
            let elapsed = (now - loc.received_at).max(0);
            let is_online = elapsed < state.config.offline_alert_minutes * 60;
            (d, s, is_online, Some(elapsed))
        }
        None => (None, None, false, None),
    };

    Json(LatestResponse {
        latest,
        geofence,
        distance_from_home_m,
        in_safe_zone,
        online,
        offline_seconds,
        recent_alerts,
        server_time: now,
    })
    .into_response()
}

pub async fn get_track(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<TrackQuery>,
) -> impl IntoResponse {
    if !verify_viewer(&headers, None, &state) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "unauthorized" })),
        )
            .into_response();
    }

    let date_str = q.date.unwrap_or_default();
    match state.db.get_track_by_cn_date(&date_str) {
        Ok(points) => Json(serde_json::json!({
            "count": points.len(),
            "points": points
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn update_geofence(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<UpdateGeofenceRequest>,
) -> impl IntoResponse {
    if !verify_viewer(&headers, None, &state) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "unauthorized" })),
        )
            .into_response();
    }

    let (wgs_lat, wgs_lng) = if req.coord_type.as_deref() == Some("gcj02") {
        let wgs = gcj02_to_wgs84(req.home_lat, req.home_lng);
        (wgs.lat, wgs.lng)
    } else {
        (req.home_lat, req.home_lng)
    };

    let radius = req.safe_radius_m.clamp(50.0, 50_000.0);
    match state
        .db
        .update_geofence(wgs_lat, wgs_lng, radius, req.enabled)
    {
        Ok(gf) => Json(serde_json::json!({ "ok": true, "geofence": gf })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<TokenQuery>,
) -> impl IntoResponse {
    if !verify_viewer(&headers, q.token.as_deref(), &state) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: Arc<AppState>) {
    let mut rx = state.tx.subscribe();
    let (mut sender, mut receiver) = socket.split();

    let send_task = tokio::spawn(async move {
        while let Ok(msg) = rx.recv().await {
            if sender.send(Message::Text(msg.into())).await.is_err() {
                break;
            }
        }
    });

    while let Some(Ok(msg)) = receiver.next().await {
        if matches!(msg, Message::Close(_)) {
            break;
        }
    }

    send_task.abort();
}
