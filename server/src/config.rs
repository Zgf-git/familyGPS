use std::env;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub bind_addr: String,
    pub db_path: String,
    pub web_dir: String,
    pub device_token: String,
    pub viewer_token: String,
    pub default_home_lat: f64,
    pub default_home_lng: f64,
    pub default_safe_radius_m: f64,
    pub low_battery_threshold: i32,
    pub offline_alert_minutes: i64,
    pub bark_url: Option<String>,
    pub amap_web_key: Option<String>,
}

impl AppConfig {
    pub fn from_env() -> Self {
        let _ = dotenvy::dotenv();

        let bark_url = env::var("BARK_URL")
            .ok()
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty());

        let amap_web_key = env::var("AMAP_WEB_KEY")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        Self {
            bind_addr: env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string()),
            db_path: env::var("DB_PATH").unwrap_or_else(|_| "./data/gps.db".to_string()),
            web_dir: env::var("WEB_DIR").unwrap_or_else(|_| "../web".to_string()),
            device_token: env::var("DEVICE_TOKEN")
                .unwrap_or_else(|_| "change-me-device-secret-2026".to_string()),
            viewer_token: env::var("VIEWER_TOKEN")
                .unwrap_or_else(|_| "change-me-viewer-secret-2026".to_string()),
            default_home_lat: env::var("HOME_LAT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(39.9042),
            default_home_lng: env::var("HOME_LNG")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(116.4074),
            default_safe_radius_m: env::var("SAFE_RADIUS_M")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(1000.0),
            low_battery_threshold: env::var("LOW_BATTERY_THRESHOLD")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(20),
            offline_alert_minutes: env::var("OFFLINE_ALERT_MINUTES")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(15),
            bark_url,
            amap_web_key,
        }
    }
}
