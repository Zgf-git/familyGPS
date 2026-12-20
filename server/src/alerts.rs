use std::collections::HashMap;
use std::sync::Mutex;

use chrono::Utc;
use serde_json::json;
use tracing::{info, warn};

use crate::db::{AlertRecord, Database, LocationRecord};

/// 告警冷却控制，避免同类型告警短时间刷屏
pub struct AlertManager {
    last_sent: Mutex<HashMap<String, i64>>,
    cooldown_secs: i64,
    bark_url: Option<String>,
    http: reqwest::Client,
}

impl AlertManager {
    pub fn new(bark_url: Option<String>) -> Self {
        Self {
            last_sent: Mutex::new(HashMap::new()),
            cooldown_secs: 600, // 同类型告警默认 10 分钟内最多推送一次
            bark_url,
            http: reqwest::Client::new(),
        }
    }

    fn should_trigger(&self, key: &str) -> bool {
        let now = Utc::now().timestamp();
        let mut map = self.last_sent.lock().unwrap();
        if let Some(&prev) = map.get(key) {
            if now - prev < self.cooldown_secs {
                return false;
            }
        }
        map.insert(key.to_string(), now);
        true
    }

    pub fn clear_cooldown(&self, key: &str) {
        let mut map = self.last_sent.lock().unwrap();
        map.remove(key);
    }

    pub async fn check_location_alerts(
        &self,
        db: &Database,
        loc: &LocationRecord,
        low_battery_threshold: i32,
    ) -> Vec<AlertRecord> {
        let mut triggered = Vec::new();

        // 1. 多安全区电子围栏检查（只要在任意一个安全区内即安全）
        if let Ok(eval) = db.evaluate_safe_zones(loc) {
            if !eval.in_safe_zone {
                if self.should_trigger("geofence_exit") {
                    let title = "⚠️ 父亲已离开所有安全区域";
                    let nearest_name = eval.nearest_zone_name.as_deref().unwrap_or("安全区");
                    let dist = eval.nearest_distance_m.unwrap_or(0.0);
                    let msg = format!(
                        "当前距离最近的【{}】约 {:.0} 米，剩余电量 {}%，请打开定位页面查看。",
                        nearest_name,
                        dist,
                        if loc.battery >= 0 {
                            loc.battery.to_string()
                        } else {
                            "未知".to_string()
                        }
                    );
                    if let Ok(rec) = db.insert_alert("geofence_exit", title, &msg) {
                        self.send_bark(title, &msg, "timeSensitive").await;
                        triggered.push(rec);
                    }
                }
            } else {
                // 回到任意安全区后重置冷却
                self.clear_cooldown("geofence_exit");
            }
        }

        // 2. 低电量检查
        if loc.battery >= 0 && loc.battery <= low_battery_threshold && !loc.is_charging {
            if self.should_trigger("low_battery") {
                let title = "🔋 父亲手机电量过低";
                let msg = format!("小米手机剩余电量仅 {}%，请提醒充电或尽快联系。", loc.battery);
                if let Ok(rec) = db.insert_alert("low_battery", title, &msg) {
                    self.send_bark(title, &msg, "active").await;
                    triggered.push(rec);
                }
            }
        } else if loc.battery > low_battery_threshold + 5 || loc.is_charging {
            self.clear_cooldown("low_battery");
        }

        // 只要有新位置上报，就清除失联告警冷却
        self.clear_cooldown("offline");

        triggered
    }

    pub async fn check_offline_alert(
        &self,
        db: &Database,
        offline_minutes: i64,
    ) -> Option<AlertRecord> {
        let latest = db.get_latest_location().ok().flatten()?;
        let now = Utc::now().timestamp();
        let elapsed_min = (now - latest.received_at) / 60;
        if elapsed_min >= offline_minutes && self.should_trigger("offline") {
            let title = "📡 父亲手机长时间未上报位置";
            let msg = format!(
                "已超过 {} 分钟未收到定位更新（最后电量 {}%），可能关机、无信号或后台被清理。",
                elapsed_min,
                if latest.battery >= 0 {
                    latest.battery.to_string()
                } else {
                    "未知".to_string()
                }
            );
            if let Ok(rec) = db.insert_alert("offline", title, &msg) {
                self.send_bark(title, &msg, "timeSensitive").await;
                return Some(rec);
            }
        }
        None
    }

    async fn send_bark(&self, title: &str, body: &str, level: &str) {
        let Some(base_url) = &self.bark_url else {
            return;
        };
        let payload = json!({
            "title": title,
            "body": body,
            "level": level,
            "group": "父亲守护"
        });
        match self.http.post(base_url).json(&payload).send().await {
            Ok(resp) if resp.status().is_success() => {
                info!("Bark 推送成功: {}", title);
            }
            Ok(resp) => {
                warn!("Bark 推送失败, HTTP {}", resp.status());
            }
            Err(err) => {
                warn!("Bark 推送异常: {}", err);
            }
        }
    }
}
