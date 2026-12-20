mod alerts;
mod api;
mod config;
mod coord;
mod db;

use std::sync::Arc;
use std::time::Duration;

use axum::{
    routing::{delete, get, post},
    Router,
};
use tokio::sync::broadcast;
use tower_http::{
    cors::CorsLayer,
    services::{ServeDir, ServeFile},
};
use tracing::info;

use crate::{alerts::AlertManager, api::AppState, config::AppConfig, db::Database};

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "family_gps_server=info,tower_http=info".into()),
        )
        .init();

    let config = AppConfig::from_env();
    let db = Database::open(
        &config.db_path,
        config.default_home_lat,
        config.default_home_lng,
        config.default_safe_radius_m,
    )
    .expect("Failed to open SQLite database");

    let alerts = AlertManager::new(config.bark_url.clone());
    let (tx, _rx) = broadcast::channel::<String>(64);

    let state = Arc::new(AppState {
        config: config.clone(),
        db,
        alerts,
        tx,
        http: reqwest::Client::new(),
    });

    // 后台失联检测任务（每 60 秒检查一次）
    let monitor_state = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(60));
        loop {
            interval.tick().await;
            if let Some(alert) = monitor_state
                .alerts
                .check_offline_alert(&monitor_state.db, monitor_state.config.offline_alert_minutes)
                .await
            {
                let ws_msg = serde_json::json!({
                    "type": "alert",
                    "alert": alert
                });
                let _ = monitor_state.tx.send(ws_msg.to_string());
            }
        }
    });

    let index_file = format!("{}/index.html", config.web_dir.trim_end_matches('/'));
    let static_service = ServeDir::new(&config.web_dir).fallback(ServeFile::new(index_file));

    let app = Router::new()
        .route("/api/health", get(api::health))
        .route("/api/report", post(api::report_location))
        .route("/api/latest", get(api::get_latest))
        .route("/api/track", get(api::get_track))
        .route("/api/config/geofence", post(api::update_geofence))
        .route("/api/safe-zones", get(api::list_safe_zones).post(api::add_safe_zone))
        .route("/api/safe-zones/{id}", delete(api::delete_safe_zone))
        .route("/api/geocode", get(api::geocode_address))
        .route("/api/ws", get(api::ws_handler))
        .fallback_service(static_service)
        .layer(CorsLayer::permissive())
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&config.bind_addr)
        .await
        .expect("Failed to bind address");

    info!("父亲安全定位服务已启动: http://{}", config.bind_addr);
    info!("前端目录: {}", config.web_dir);
    info!("数据库路径: {}", config.db_path);

    axum::serve(listener, app).await.expect("Server error");
}
