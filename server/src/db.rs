use std::path::Path;
use std::sync::Mutex;

use chrono::{FixedOffset, NaiveDate, TimeZone, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::coord::{gcj02_to_bd09, haversine_distance_m, wgs84_to_gcj02};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LocationInput {
    pub lat: f64,
    pub lng: f64,
    #[serde(default)]
    pub accuracy: f64,
    #[serde(default)]
    pub speed: f64,
    #[serde(default = "default_battery")]
    pub battery: i32,
    #[serde(default)]
    pub is_charging: bool,
    #[serde(default = "default_provider")]
    pub provider: String,
    /// Unix timestamp in seconds (optional; defaults to server UTC now)
    pub recorded_at: Option<i64>,
}

fn default_battery() -> i32 {
    -1
}

fn default_provider() -> String {
    "gps".to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LocationRecord {
    pub id: i64,
    pub wgs_lat: f64,
    pub wgs_lng: f64,
    pub gcj_lat: f64,
    pub gcj_lng: f64,
    pub bd_lat: f64,
    pub bd_lng: f64,
    pub accuracy: f64,
    pub speed: f64,
    pub battery: i32,
    pub is_charging: bool,
    pub provider: String,
    pub recorded_at: i64,
    pub received_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GeofenceConfig {
    pub home_lat: f64,
    pub home_lng: f64,
    pub home_gcj_lat: f64,
    pub home_gcj_lng: f64,
    pub safe_radius_m: f64,
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SafeZone {
    pub id: i64,
    pub name: String,
    pub wgs_lat: f64,
    pub wgs_lng: f64,
    pub gcj_lat: f64,
    pub gcj_lng: f64,
    pub radius_m: f64,
    pub enabled: bool,
}

#[derive(Clone, Debug)]
pub struct SafeZoneEval {
    pub in_safe_zone: bool,
    pub matched_zone_name: Option<String>,
    pub nearest_zone_name: Option<String>,
    pub nearest_distance_m: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AlertRecord {
    pub id: i64,
    pub alert_type: String,
    pub title: String,
    pub message: String,
    pub created_at: i64,
}

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(
        db_path: &str,
        default_home_lat: f64,
        default_home_lng: f64,
        default_safe_radius_m: f64,
    ) -> rusqlite::Result<Self> {
        if let Some(parent) = Path::new(db_path).parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;

            CREATE TABLE IF NOT EXISTS locations (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                wgs_lat REAL NOT NULL,
                wgs_lng REAL NOT NULL,
                accuracy REAL NOT NULL DEFAULT 0,
                speed REAL NOT NULL DEFAULT 0,
                battery INTEGER NOT NULL DEFAULT -1,
                is_charging INTEGER NOT NULL DEFAULT 0,
                provider TEXT NOT NULL DEFAULT 'gps',
                recorded_at INTEGER NOT NULL,
                received_at INTEGER NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_locations_recorded_at ON locations(recorded_at DESC);

            CREATE TABLE IF NOT EXISTS alerts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                alert_type TEXT NOT NULL,
                title TEXT NOT NULL,
                message TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_alerts_created_at ON alerts(created_at DESC);

            CREATE TABLE IF NOT EXISTS geofence (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                home_lat REAL NOT NULL,
                home_lng REAL NOT NULL,
                safe_radius_m REAL NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1
            );

            CREATE TABLE IF NOT EXISTS safe_zones (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                wgs_lat REAL NOT NULL,
                wgs_lng REAL NOT NULL,
                radius_m REAL NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1
            );
            ",
        )?;

        conn.execute(
            "INSERT OR IGNORE INTO geofence (id, home_lat, home_lng, safe_radius_m, enabled) VALUES (1, ?1, ?2, ?3, 1)",
            params![default_home_lat, default_home_lng, default_safe_radius_m],
        )?;

        // 首次升级迁移：如果 safe_zones 为空，将旧 geofence 迁移为第一个“家”安全区
        let zone_count: i64 =
            conn.query_row("SELECT COUNT(*) FROM safe_zones", [], |r| r.get(0))?;
        if zone_count == 0 {
            let (lat, lng, radius, enabled): (f64, f64, f64, i32) = conn.query_row(
                "SELECT home_lat, home_lng, safe_radius_m, enabled FROM geofence WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )?;
            conn.execute(
                "INSERT INTO safe_zones (name, wgs_lat, wgs_lng, radius_m, enabled) VALUES (?1, ?2, ?3, ?4, ?5)",
                params!["家", lat, lng, radius, enabled],
            )?;
        }

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn insert_location(&self, input: &LocationInput) -> rusqlite::Result<LocationRecord> {
        let now = Utc::now().timestamp();
        let recorded_at = input.recorded_at.unwrap_or(now);
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO locations (wgs_lat, wgs_lng, accuracy, speed, battery, is_charging, provider, recorded_at, received_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                input.lat,
                input.lng,
                input.accuracy,
                input.speed,
                input.battery,
                if input.is_charging { 1 } else { 0 },
                input.provider,
                recorded_at,
                now
            ],
        )?;
        let id = conn.last_insert_rowid();
        Ok(Self::to_record(
            id,
            input.lat,
            input.lng,
            input.accuracy,
            input.speed,
            input.battery,
            input.is_charging,
            input.provider.clone(),
            recorded_at,
            now,
        ))
    }

    pub fn get_latest_location(&self) -> rusqlite::Result<Option<LocationRecord>> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT id, wgs_lat, wgs_lng, accuracy, speed, battery, is_charging, provider, recorded_at, received_at
             FROM locations ORDER BY recorded_at DESC, id DESC LIMIT 1",
            [],
            |row| {
                Ok(Self::to_record(
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get::<_, i32>(6)? != 0,
                    row.get(7)?,
                    row.get(8)?,
                    row.get(9)?,
                ))
            },
        )
        .optional()
    }

    /// 按中国北京时间 (UTC+8) 的 YYYY-MM-DD 查询当天轨迹
    pub fn get_track_by_cn_date(&self, date_str: &str) -> rusqlite::Result<Vec<LocationRecord>> {
        let cst = FixedOffset::east_opt(8 * 3600).unwrap();
        let date = NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
            .unwrap_or_else(|_| Utc::now().with_timezone(&cst).date_naive());
        let start_ts = cst
            .from_local_datetime(&date.and_hms_opt(0, 0, 0).unwrap())
            .single()
            .unwrap()
            .timestamp();
        let end_ts = start_ts + 86400;

        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, wgs_lat, wgs_lng, accuracy, speed, battery, is_charging, provider, recorded_at, received_at
             FROM locations
             WHERE recorded_at >= ?1 AND recorded_at < ?2
             ORDER BY recorded_at ASC, id ASC",
        )?;

        let rows = stmt.query_map(params![start_ts, end_ts], |row| {
            Ok(Self::to_record(
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
                row.get::<_, i32>(6)? != 0,
                row.get(7)?,
                row.get(8)?,
                row.get(9)?,
            ))
        })?;

        let mut list = Vec::new();
        for item in rows {
            list.push(item?);
        }
        Ok(list)
    }

    pub fn get_geofence(&self) -> rusqlite::Result<GeofenceConfig> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT home_lat, home_lng, safe_radius_m, enabled FROM geofence WHERE id = 1",
            [],
            |row| {
                let home_lat: f64 = row.get(0)?;
                let home_lng: f64 = row.get(1)?;
                let gcj = wgs84_to_gcj02(home_lat, home_lng);
                Ok(GeofenceConfig {
                    home_lat,
                    home_lng,
                    home_gcj_lat: gcj.lat,
                    home_gcj_lng: gcj.lng,
                    safe_radius_m: row.get(2)?,
                    enabled: row.get::<_, i32>(3)? != 0,
                })
            },
        )
    }

    pub fn update_geofence(
        &self,
        home_lat: f64,
        home_lng: f64,
        safe_radius_m: f64,
        enabled: bool,
    ) -> rusqlite::Result<GeofenceConfig> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE geofence SET home_lat = ?1, home_lng = ?2, safe_radius_m = ?3, enabled = ?4 WHERE id = 1",
            params![home_lat, home_lng, safe_radius_m, if enabled { 1 } else { 0 }],
        )?;
        let gcj = wgs84_to_gcj02(home_lat, home_lng);
        Ok(GeofenceConfig {
            home_lat,
            home_lng,
            home_gcj_lat: gcj.lat,
            home_gcj_lng: gcj.lng,
            safe_radius_m,
            enabled,
        })
    }

    pub fn list_safe_zones(&self) -> rusqlite::Result<Vec<SafeZone>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, name, wgs_lat, wgs_lng, radius_m, enabled FROM safe_zones ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let wgs_lat: f64 = row.get(2)?;
            let wgs_lng: f64 = row.get(3)?;
            let gcj = wgs84_to_gcj02(wgs_lat, wgs_lng);
            Ok(SafeZone {
                id: row.get(0)?,
                name: row.get(1)?,
                wgs_lat,
                wgs_lng,
                gcj_lat: gcj.lat,
                gcj_lng: gcj.lng,
                radius_m: row.get(4)?,
                enabled: row.get::<_, i32>(5)? != 0,
            })
        })?;
        let mut list = Vec::new();
        for item in rows {
            list.push(item?);
        }
        Ok(list)
    }

    pub fn add_safe_zone(
        &self,
        name: &str,
        wgs_lat: f64,
        wgs_lng: f64,
        radius_m: f64,
    ) -> rusqlite::Result<SafeZone> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO safe_zones (name, wgs_lat, wgs_lng, radius_m, enabled) VALUES (?1, ?2, ?3, ?4, 1)",
            params![name, wgs_lat, wgs_lng, radius_m],
        )?;
        let id = conn.last_insert_rowid();
        let gcj = wgs84_to_gcj02(wgs_lat, wgs_lng);
        Ok(SafeZone {
            id,
            name: name.to_string(),
            wgs_lat,
            wgs_lng,
            gcj_lat: gcj.lat,
            gcj_lng: gcj.lng,
            radius_m,
            enabled: true,
        })
    }

    pub fn delete_safe_zone(&self, id: i64) -> rusqlite::Result<bool> {
        let conn = self.conn.lock().unwrap();
        let affected = conn.execute("DELETE FROM safe_zones WHERE id = ?1", params![id])?;
        Ok(affected > 0)
    }

    pub fn evaluate_safe_zones(&self, loc: &LocationRecord) -> rusqlite::Result<SafeZoneEval> {
        let zones = self.list_safe_zones()?;
        let enabled_zones: Vec<&SafeZone> = zones.iter().filter(|z| z.enabled).collect();
        if enabled_zones.is_empty() {
            return Ok(SafeZoneEval {
                in_safe_zone: true,
                matched_zone_name: None,
                nearest_zone_name: None,
                nearest_distance_m: None,
            });
        }

        let mut nearest_dist = f64::MAX;
        let mut nearest_name: Option<String> = None;
        let mut matched_name: Option<String> = None;
        let mut matched_dist = f64::MAX;

        for z in enabled_zones {
            let d = haversine_distance_m(loc.wgs_lat, loc.wgs_lng, z.wgs_lat, z.wgs_lng);
            if d < nearest_dist {
                nearest_dist = d;
                nearest_name = Some(z.name.clone());
            }
            if d <= z.radius_m && d < matched_dist {
                matched_dist = d;
                matched_name = Some(z.name.clone());
            }
        }

        Ok(SafeZoneEval {
            in_safe_zone: matched_name.is_some(),
            matched_zone_name: matched_name,
            nearest_zone_name: nearest_name,
            nearest_distance_m: if nearest_dist < f64::MAX {
                Some(nearest_dist)
            } else {
                None
            },
        })
    }

    pub fn insert_alert(
        &self,
        alert_type: &str,
        title: &str,
        message: &str,
    ) -> rusqlite::Result<AlertRecord> {
        let now = Utc::now().timestamp();
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO alerts (alert_type, title, message, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![alert_type, title, message, now],
        )?;
        let id = conn.last_insert_rowid();
        Ok(AlertRecord {
            id,
            alert_type: alert_type.to_string(),
            title: title.to_string(),
            message: message.to_string(),
            created_at: now,
        })
    }

    pub fn get_recent_alerts(&self, limit: i64) -> rusqlite::Result<Vec<AlertRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, alert_type, title, message, created_at FROM alerts ORDER BY created_at DESC, id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |row| {
            Ok(AlertRecord {
                id: row.get(0)?,
                alert_type: row.get(1)?,
                title: row.get(2)?,
                message: row.get(3)?,
                created_at: row.get(4)?,
            })
        })?;
        let mut list = Vec::new();
        for item in rows {
            list.push(item?);
        }
        Ok(list)
    }

    #[allow(clippy::too_many_arguments)]
    fn to_record(
        id: i64,
        wgs_lat: f64,
        wgs_lng: f64,
        accuracy: f64,
        speed: f64,
        battery: i32,
        is_charging: bool,
        provider: String,
        recorded_at: i64,
        received_at: i64,
    ) -> LocationRecord {
        let gcj = wgs84_to_gcj02(wgs_lat, wgs_lng);
        let bd = gcj02_to_bd09(gcj.lat, gcj.lng);
        LocationRecord {
            id,
            wgs_lat,
            wgs_lng,
            gcj_lat: gcj.lat,
            gcj_lng: gcj.lng,
            bd_lat: bd.lat,
            bd_lng: bd.lng,
            accuracy,
            speed,
            battery,
            is_charging,
            provider,
            recorded_at,
            received_at,
        }
    }
}
