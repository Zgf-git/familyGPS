use std::sync::Arc;

use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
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
    coord::{gcj02_to_wgs84, wgs84_to_gcj02},
    db::{AlertRecord, Database, GeofenceConfig, LocationInput, LocationRecord, SafeZone},
};

pub struct AppState {
    pub config: AppConfig,
    pub db: Database,
    pub alerts: AlertManager,
    pub tx: broadcast::Sender<String>,
    pub http: reqwest::Client,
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
    pub safe_zones: Vec<SafeZone>,
    pub distance_from_home_m: Option<f64>,
    pub nearest_zone_name: Option<String>,
    pub matched_zone_name: Option<String>,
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
pub struct GeocodeQuery {
    pub q: String,
}

#[derive(Deserialize)]
pub struct UpdateGeofenceRequest {
    pub home_lat: f64,
    pub home_lng: f64,
    #[serde(default)]
    pub coord_type: Option<String>,
    pub safe_radius_m: f64,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Deserialize)]
pub struct AddSafeZoneRequest {
    pub name: String,
    pub lat: f64,
    pub lng: f64,
    #[serde(default)]
    pub coord_type: Option<String>,
    pub radius_m: f64,
}

#[derive(Deserialize)]
struct NominatimItem {
    display_name: String,
    lat: String,
    lon: String,
}

#[derive(Deserialize)]
struct AmapSearchResponse {
    #[serde(default)]
    pois: Vec<AmapPoi>,
}

#[derive(Deserialize)]
struct AmapPoi {
    name: String,
    #[serde(default)]
    address: serde_json::Value,
    #[serde(default)]
    cityname: String,
    #[serde(default)]
    adname: String,
    #[serde(default)]
    location: String,
}

#[derive(Serialize)]
pub struct GeocodeResult {
    pub name: String,
    pub wgs_lat: f64,
    pub wgs_lng: f64,
    pub gcj_lat: f64,
    pub gcj_lng: f64,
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

        let eval = state.db.evaluate_safe_zones(&latest).ok();
        let ws_msg = serde_json::json!({
            "type": "location_update",
            "location": latest,
            "distance_from_home_m": eval.as_ref().and_then(|e| e.nearest_distance_m),
            "in_safe_zone": eval.as_ref().map(|e| e.in_safe_zone),
            "matched_zone_name": eval.as_ref().and_then(|e| e.matched_zone_name.clone()),
            "nearest_zone_name": eval.as_ref().and_then(|e| e.nearest_zone_name.clone()),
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
    let safe_zones = state.db.list_safe_zones().unwrap_or_default();
    let recent_alerts = state.db.get_recent_alerts(20).unwrap_or_default();
    let now = Utc::now().timestamp();

    let (
        distance_from_home_m,
        nearest_zone_name,
        matched_zone_name,
        in_safe_zone,
        online,
        offline_seconds,
    ) = match &latest {
        Some(loc) => {
            let eval = state.db.evaluate_safe_zones(loc).ok();
            let elapsed = (now - loc.received_at).max(0);
            let is_online = elapsed < state.config.offline_alert_minutes * 60;
            (
                eval.as_ref().and_then(|e| e.nearest_distance_m),
                eval.as_ref().and_then(|e| e.nearest_zone_name.clone()),
                eval.as_ref().and_then(|e| e.matched_zone_name.clone()),
                eval.as_ref().map(|e| e.in_safe_zone),
                is_online,
                Some(elapsed),
            )
        }
        None => (None, None, None, None, false, None),
    };

    Json(LatestResponse {
        latest,
        geofence,
        safe_zones,
        distance_from_home_m,
        nearest_zone_name,
        matched_zone_name,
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

pub async fn list_safe_zones(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if !verify_viewer(&headers, None, &state) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "unauthorized" })),
        )
            .into_response();
    }
    match state.db.list_safe_zones() {
        Ok(zones) => Json(serde_json::json!({ "safe_zones": zones })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn add_safe_zone(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<AddSafeZoneRequest>,
) -> impl IntoResponse {
    if !verify_viewer(&headers, None, &state) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "unauthorized" })),
        )
            .into_response();
    }
    let name = req.name.trim();
    let name = if name.is_empty() { "安全区" } else { name };
    let (wgs_lat, wgs_lng) = if req.coord_type.as_deref() == Some("gcj02") {
        let wgs = gcj02_to_wgs84(req.lat, req.lng);
        (wgs.lat, wgs.lng)
    } else {
        (req.lat, req.lng)
    };
    let radius = req.radius_m.clamp(50.0, 50_000.0);
    match state.db.add_safe_zone(name, wgs_lat, wgs_lng, radius) {
        Ok(zone) => Json(serde_json::json!({ "ok": true, "safe_zone": zone })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn delete_safe_zone(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> impl IntoResponse {
    if !verify_viewer(&headers, None, &state) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "unauthorized" })),
        )
            .into_response();
    }
    match state.db.delete_safe_zone(id) {
        Ok(deleted) => Json(serde_json::json!({ "ok": deleted })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

/// 代理国内地址关键字搜索：
/// 1. 优先使用高德 Web 服务 POI 搜索（与苹果地图中国区同源，国内小区/公园/门牌号全覆盖）
/// 2. 未配置 AMAP_WEB_KEY 时回退到 OpenStreetMap Nominatim
pub async fn geocode_address(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<GeocodeQuery>,
) -> impl IntoResponse {
    if !verify_viewer(&headers, None, &state) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "unauthorized" })),
        )
            .into_response();
    }
    let keyword = q.q.trim();
    if keyword.is_empty() {
        return Json(serde_json::json!({ "results": [] })).into_response();
    }

    // 优先：高德 POI 搜索（直接返回 GCJ-02 坐标）
    if let Some(amap_key) = &state.config.amap_web_key {
        let resp = state
            .http
            .get("https://restapi.amap.com/v3/place/text")
            .query(&[
                ("key", amap_key.as_str()),
                ("keywords", keyword),
                ("offset", "8"),
                ("page", "1"),
                ("extensions", "base"),
            ])
            .send()
            .await;

        if let Ok(r) = resp {
            if let Ok(parsed) = r.json::<AmapSearchResponse>().await {
                let results: Vec<GeocodeResult> = parsed
                    .pois
                    .into_iter()
                    .filter_map(|poi| {
                        let mut parts = poi.location.split(',');
                        let gcj_lng = parts.next()?.parse::<f64>().ok()?;
                        let gcj_lat = parts.next()?.parse::<f64>().ok()?;
                        let wgs = gcj02_to_wgs84(gcj_lat, gcj_lng);
                        let addr_str = poi.address.as_str().unwrap_or("");
                        let display = if addr_str.is_empty() {
                            format!("{} ({}{})", poi.name, poi.cityname, poi.adname)
                        } else {
                            format!("{} - {}{}{}", poi.name, poi.cityname, poi.adname, addr_str)
                        };
                        Some(GeocodeResult {
                            name: display,
                            wgs_lat: wgs.lat,
                            wgs_lng: wgs.lng,
                            gcj_lat,
                            gcj_lng,
                        })
                    })
                    .collect();

                return Json(serde_json::json!({
                    "source": "amap",
                    "results": results
                }))
                .into_response();
            }
        }
    }

    // 兜底：OpenStreetMap Nominatim
    let resp = state
        .http
        .get("https://nominatim.openstreetmap.org/search")
        .header("User-Agent", "FamilyGPSTracker/1.0")
        .header("Accept-Language", "zh-CN,zh;q=0.9")
        .query(&[
            ("q", keyword),
            ("format", "json"),
            ("limit", "6"),
            ("countrycodes", "cn"),
        ])
        .send()
        .await;

    let items: Vec<NominatimItem> = match resp {
        Ok(r) => r.json().await.unwrap_or_default(),
        Err(_) => Vec::new(),
    };

    let results: Vec<GeocodeResult> = items
        .into_iter()
        .filter_map(|it| {
            let wgs_lat = it.lat.parse::<f64>().ok()?;
            let wgs_lng = it.lon.parse::<f64>().ok()?;
            let gcj = wgs84_to_gcj02(wgs_lat, wgs_lng);
            Some(GeocodeResult {
                name: it.display_name,
                wgs_lat,
                wgs_lng,
                gcj_lat: gcj.lat,
                gcj_lng: gcj.lng,
            })
        })
        .collect();

    Json(serde_json::json!({
        "source": "osm",
        "results": results
    }))
    .into_response()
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
