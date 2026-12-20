use std::f64::consts::PI;

const A: f64 = 6378245.0;
const EE: f64 = 0.00669342162296594323;
const X_PI: f64 = PI * 3000.0 / 180.0;

#[derive(Clone, Copy, Debug)]
pub struct LatLng {
    pub lat: f64,
    pub lng: f64,
}

fn out_of_china(lat: f64, lng: f64) -> bool {
    !(72.004..=137.8347).contains(&lng) || !(0.8293..=55.8271).contains(&lat)
}

fn transform_lat(x: f64, y: f64) -> f64 {
    let mut ret = -100.0
        + 2.0 * x
        + 3.0 * y
        + 0.2 * y * y
        + 0.1 * x * y
        + 0.2 * x.abs().sqrt();
    ret += (20.0 * (6.0 * x * PI).sin() + 20.0 * (2.0 * x * PI).sin()) * 2.0 / 3.0;
    ret += (20.0 * (y * PI).sin() + 40.0 * (y / 3.0 * PI).sin()) * 2.0 / 3.0;
    ret += (160.0 * (y / 12.0 * PI).sin() + 320.0 * (y * PI / 30.0).sin()) * 2.0 / 3.0;
    ret
}

fn transform_lng(x: f64, y: f64) -> f64 {
    let mut ret = 300.0
        + x
        + 2.0 * y
        + 0.1 * x * x
        + 0.1 * x * y
        + 0.1 * x.abs().sqrt();
    ret += (20.0 * (6.0 * x * PI).sin() + 20.0 * (2.0 * x * PI).sin()) * 2.0 / 3.0;
    ret += (20.0 * (x * PI).sin() + 40.0 * (x / 3.0 * PI).sin()) * 2.0 / 3.0;
    ret += (150.0 * (x / 12.0 * PI).sin() + 300.0 * (x / 30.0 * PI).sin()) * 2.0 / 3.0;
    ret
}

/// 将 GPS 原始坐标 (WGS-84) 转换为中国火星坐标 (GCJ-02，高德/腾讯/苹果地图中国区使用)
pub fn wgs84_to_gcj02(lat: f64, lng: f64) -> LatLng {
    if out_of_china(lat, lng) {
        return LatLng { lat, lng };
    }
    let mut dlat = transform_lat(lng - 105.0, lat - 35.0);
    let mut dlng = transform_lng(lng - 105.0, lat - 35.0);
    let radlat = lat / 180.0 * PI;
    let mut magic = radlat.sin();
    magic = 1.0 - EE * magic * magic;
    let sqrtmagic = magic.sqrt();
    dlat = (dlat * 180.0) / ((A * (1.0 - EE)) / (magic * sqrtmagic) * PI);
    dlng = (dlng * 180.0) / (A / sqrtmagic * radlat.cos() * PI);
    LatLng {
        lat: lat + dlat,
        lng: lng + dlng,
    }
}

/// 将 GCJ-02 粗略反算回 WGS-84（用于网页端在 GCJ-02 地图选点保存安全区）
pub fn gcj02_to_wgs84(lat: f64, lng: f64) -> LatLng {
    if out_of_china(lat, lng) {
        return LatLng { lat, lng };
    }
    let gcj = wgs84_to_gcj02(lat, lng);
    LatLng {
        lat: lat * 2.0 - gcj.lat,
        lng: lng * 2.0 - gcj.lng,
    }
}

/// 将 GCJ-02 转换为百度坐标 (BD-09，用于一键唤起百度地图导航)
pub fn gcj02_to_bd09(lat: f64, lng: f64) -> LatLng {
    let z = (lng * lng + lat * lat).sqrt() + 0.00002 * (lat * X_PI).sin();
    let theta = lat.atan2(lng) + 0.000003 * (lng * X_PI).cos();
    LatLng {
        lat: z * theta.sin() + 0.006,
        lng: z * theta.cos() + 0.0065,
    }
}

/// 计算两个 WGS-84 坐标点之间的球面距离（单位：米）
pub fn haversine_distance_m(lat1: f64, lng1: f64, lat2: f64, lng2: f64) -> f64 {
    let r = 6371000.0_f64;
    let d_lat = (lat2 - lat1).to_radians();
    let d_lng = (lng2 - lng1).to_radians();
    let a = (d_lat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (d_lng / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());
    r * c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wgs84_gcj02_roundtrip_beijing() {
        let wgs_lat = 39.908722;
        let wgs_lng = 116.397499;
        let gcj = wgs84_to_gcj02(wgs_lat, wgs_lng);
        assert!((gcj.lat - wgs_lat).abs() > 0.0005);
        assert!((gcj.lng - wgs_lng).abs() > 0.001);

        let back = gcj02_to_wgs84(gcj.lat, gcj.lng);
        assert!((back.lat - wgs_lat).abs() < 1e-4);
        assert!((back.lng - wgs_lng).abs() < 1e-4);
    }

    #[test]
    fn test_haversine_distance() {
        let d = haversine_distance_m(39.9042, 116.4074, 39.9142, 116.4074);
        assert!((d - 1111.95).abs() < 15.0);
    }
}
