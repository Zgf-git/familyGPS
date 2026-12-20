const TOKEN_KEY = "family_gps_viewer_token";

let viewerToken = localStorage.getItem(TOKEN_KEY) || "";
let map = null;
let streetLayer = null;
let satelliteLayer = null;
let isSatellite = false;
let fatherMarker = null;
let accuracyCircle = null;
let homeMarker = null;
let geofenceCircle = null;
let trackPolyline = null;
let latestData = null;
let ws = null;
let hasCenteredOnce = false;

function initMap() {
  map = L.map("map", {
    center: [39.9042, 116.4074],
    zoom: 15,
    zoomControl: false,
  });

  // 高德街道图（GCJ-02，国内直连无需 Key，与后端坐标纠偏严格匹配）
  streetLayer = L.tileLayer(
    "https://webrd0{s}.is.autonavi.com/appmaptile?lang=zh_cn&size=1&scale=1&style=8&x={x}&y={y}&z={z}",
    {
      subdomains: "1234",
      maxZoom: 18,
      attribution: "高德地图",
    }
  ).addTo(map);

  // 高德卫星图
  satelliteLayer = L.tileLayer(
    "https://webst0{s}.is.autonavi.com/appmaptile?style=6&x={x}&y={y}&z={z}",
    {
      subdomains: "1234",
      maxZoom: 18,
      attribution: "高德卫星",
    }
  );
}

function authHeaders() {
  return {
    Authorization: `Bearer ${viewerToken}`,
    "Content-Type": "application/json",
  };
}

function formatTimeAgo(unixSec) {
  if (!unixSec) return "--";
  const diff = Math.max(0, Math.floor(Date.now() / 1000) - unixSec);
  if (diff < 60) return `${diff} 秒前`;
  if (diff < 3600) return `${Math.floor(diff / 60)} 分钟前`;
  if (diff < 86400) return `${Math.floor(diff / 3600)} 小时前`;
  const d = new Date(unixSec * 1000);
  return `${d.getMonth() + 1}-${d.getDate()} ${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

function formatDistance(meters) {
  if (meters == null) return "--";
  if (meters < 1000) return `${Math.round(meters)} 米`;
  return `${(meters / 1000).toFixed(2)} 公里`;
}

function renderGeofence(gf) {
  if (!gf) return;
  const pos = [gf.home_gcj_lat, gf.home_gcj_lng];
  if (!homeMarker) {
    const icon = L.divIcon({
      className: "",
      html: `<div class="home-marker">家</div>`,
      iconSize: [26, 26],
      iconAnchor: [13, 13],
    });
    homeMarker = L.marker(pos, { icon }).addTo(map);
  } else {
    homeMarker.setLatLng(pos);
  }

  if (!geofenceCircle) {
    geofenceCircle = L.circle(pos, {
      radius: gf.safe_radius_m,
      color: "#30d158",
      fillColor: "#30d158",
      fillOpacity: 0.08,
      weight: 2,
      dashArray: "6, 6",
    }).addTo(map);
  } else {
    geofenceCircle.setLatLng(pos);
    geofenceCircle.setRadius(gf.safe_radius_m);
  }
}

function renderLatest(data) {
  latestData = data;
  if (data.geofence) {
    renderGeofence(data.geofence);
    document.getElementById("safeRadiusInput").value = String(Math.round(data.geofence.safe_radius_m));
  }

  const dot = document.getElementById("statusDot");
  const safeBadge = document.getElementById("safeBadge");
  const batteryBadge = document.getElementById("batteryBadge");
  const updateTimeText = document.getElementById("updateTimeText");
  const distanceText = document.getElementById("distanceText");
  const accuracyText = document.getElementById("accuracyText");
  const alertBanner = document.getElementById("alertBanner");

  if (!data.latest) {
    dot.className = "status-dot";
    safeBadge.className = "pill";
    safeBadge.textContent = "等待小米手机首次上报";
    return;
  }

  const loc = data.latest;
  const pos = [loc.gcj_lat, loc.gcj_lng];

  if (!fatherMarker) {
    const icon = L.divIcon({
      className: "",
      html: `<div class="father-marker"></div>`,
      iconSize: [24, 24],
      iconAnchor: [12, 12],
    });
    fatherMarker = L.marker(pos, { icon }).addTo(map);
  } else {
    fatherMarker.setLatLng(pos);
  }

  if (!accuracyCircle) {
    accuracyCircle = L.circle(pos, {
      radius: Math.max(loc.accuracy || 15, 10),
      color: "#0a84ff",
      fillColor: "#0a84ff",
      fillOpacity: 0.14,
      weight: 1,
    }).addTo(map);
  } else {
    accuracyCircle.setLatLng(pos);
    accuracyCircle.setRadius(Math.max(loc.accuracy || 15, 10));
  }

  if (!hasCenteredOnce) {
    map.setView(pos, 16);
    hasCenteredOnce = true;
  }

  dot.className = `status-dot ${data.online ? "online" : "offline"}`;

  if (data.in_safe_zone === false) {
    safeBadge.className = "pill danger";
    safeBadge.textContent = "⚠️ 已离开安全区";
  } else if (!data.online) {
    safeBadge.className = "pill danger";
    safeBadge.textContent = "📡 长时间未上报";
  } else {
    safeBadge.className = "pill safe";
    safeBadge.textContent = "✓ 安全区内";
  }

  const batText = loc.battery >= 0 ? `${loc.battery}%${loc.is_charging ? " ⚡" : ""}` : "--%";
  batteryBadge.textContent = `🔋 ${batText}`;
  batteryBadge.className = loc.battery >= 0 && loc.battery <= 20 && !loc.is_charging ? "pill low-bat" : "pill";

  updateTimeText.textContent = `更新：${formatTimeAgo(loc.recorded_at)}`;
  distanceText.textContent = `距家：${formatDistance(data.distance_from_home_m)}`;
  accuracyText.textContent = `精度：±${Math.round(loc.accuracy || 0)}米 (${loc.provider})`;

  if (data.in_safe_zone === false) {
    alertBanner.style.display = "block";
    alertBanner.textContent = `⚠️ 注意：父亲已超出安全区，目前距家 ${formatDistance(data.distance_from_home_m)}！`;
  } else if (!data.online) {
    alertBanner.style.display = "block";
    alertBanner.textContent = `⚠️ 注意：已超过设定时间未收到小米手机上报，最后更新于 ${formatTimeAgo(loc.received_at)}。`;
  } else {
    alertBanner.style.display = "none";
  }
}

async function fetchLatest() {
  const resp = await fetch("/api/latest", { headers: authHeaders() });
  if (resp.status === 401) {
    showLogin("密钥无效，请重新输入");
    return false;
  }
  const data = await resp.json();
  renderLatest(data);
  return true;
}

function connectWs() {
  if (ws) {
    ws.close();
  }
  const proto = location.protocol === "https:" ? "wss:" : "ws:";
  ws = new WebSocket(`${proto}//${location.host}/api/ws?token=${encodeURIComponent(viewerToken)}`);
  ws.onmessage = () => {
    fetchLatest();
  };
  ws.onclose = () => {
    if (viewerToken) {
      setTimeout(connectWs, 5000);
    }
  };
}

function showLogin(errMsg = "") {
  document.getElementById("loginBackdrop").style.display = "flex";
  document.getElementById("loginError").textContent = errMsg;
}

function hideLogin() {
  document.getElementById("loginBackdrop").style.display = "none";
}

function closeModals() {
  document.querySelectorAll(".modal-backdrop").forEach((el) => el.classList.remove("open"));
}

function openModal(id) {
  closeModals();
  document.getElementById(id).classList.add("open");
}

function todayCnString() {
  const now = new Date(Date.now() + 8 * 3600 * 1000);
  return now.toISOString().slice(0, 10);
}

async function loadTrack() {
  const date = document.getElementById("trackDate").value || todayCnString();
  const resp = await fetch(`/api/track?date=${encodeURIComponent(date)}`, { headers: authHeaders() });
  if (!resp.ok) return;
  const data = await resp.json();
  if (trackPolyline) {
    map.removeLayer(trackPolyline);
    trackPolyline = null;
  }
  const summaryEl = document.getElementById("trackSummary");
  if (!data.points || data.points.length === 0) {
    summaryEl.textContent = `${date} 暂无轨迹记录`;
    return;
  }
  const latlngs = data.points.map((p) => [p.gcj_lat, p.gcj_lng]);
  trackPolyline = L.polyline(latlngs, {
    color: "#ff9500",
    weight: 4,
    opacity: 0.9,
  }).addTo(map);
  map.fitBounds(trackPolyline.getBounds(), { padding: [50, 90] });
  summaryEl.textContent = `共加载 ${data.points.length} 个轨迹点`;
  closeModals();
}

async function saveGeofence(gcjLat, gcjLng) {
  const radius = Number(document.getElementById("safeRadiusInput").value) || 1000;
  const resp = await fetch("/api/config/geofence", {
    method: "POST",
    headers: authHeaders(),
    body: JSON.stringify({
      home_lat: gcjLat,
      home_lng: gcjLng,
      coord_type: "gcj02",
      safe_radius_m: radius,
      enabled: true,
    }),
  });
  if (resp.ok) {
    await fetchLatest();
    closeModals();
    alert("安全区已更新");
  }
}

async function bootWithToken(token) {
  viewerToken = token.trim();
  if (!viewerToken) {
    showLogin("请输入查看密钥");
    return;
  }
  const ok = await fetchLatest();
  if (ok) {
    localStorage.setItem(TOKEN_KEY, viewerToken);
    hideLogin();
    connectWs();
  }
}

document.addEventListener("DOMContentLoaded", () => {
  initMap();
  document.getElementById("trackDate").value = todayCnString();

  document.getElementById("btnLogin").addEventListener("click", () => {
    bootWithToken(document.getElementById("tokenInput").value);
  });

  document.getElementById("btnCenterFather").addEventListener("click", () => {
    if (latestData && latestData.latest) {
      map.setView([latestData.latest.gcj_lat, latestData.latest.gcj_lng], 17);
    }
  });

  document.getElementById("btnToggleLayer").addEventListener("click", () => {
    isSatellite = !isSatellite;
    if (isSatellite) {
      map.removeLayer(streetLayer);
      satelliteLayer.addTo(map);
    } else {
      map.removeLayer(satelliteLayer);
      streetLayer.addTo(map);
    }
  });

  document.getElementById("btnRefresh").addEventListener("click", () => {
    fetchLatest();
  });

  document.getElementById("btnNavigate").addEventListener("click", () => {
    if (!latestData || !latestData.latest) {
      alert("暂时还没有父亲的定位数据");
      return;
    }
    openModal("navModal");
  });

  document.getElementById("navAmap").addEventListener("click", () => {
    const loc = latestData.latest;
    // 高德地图 iOS URI (GCJ-02)
    window.location.href = `iosamap://path?sourceApplication=familygps&dlat=${loc.gcj_lat}&dlon=${loc.gcj_lng}&dname=${encodeURIComponent("父亲位置")}&dev=0&t=0`;
  });

  document.getElementById("navBaidu").addEventListener("click", () => {
    const loc = latestData.latest;
    // 百度地图 iOS URI (BD-09)
    window.location.href = `baidumap://map/direction?destination=latlng:${loc.bd_lat},${loc.bd_lng}|name:${encodeURIComponent("父亲位置")}&coord_type=bd09ll&mode=driving&src=ios.familygps`;
  });

  document.getElementById("navApple").addEventListener("click", () => {
    const loc = latestData.latest;
    // Apple 地图 (中国区使用 GCJ-02)
    window.location.href = `https://maps.apple.com/?daddr=${loc.gcj_lat},${loc.gcj_lng}&dirflg=d`;
  });

  document.getElementById("btnTrack").addEventListener("click", () => {
    openModal("trackModal");
  });

  document.getElementById("btnLoadTrack").addEventListener("click", loadTrack);

  document.getElementById("btnClearTrack").addEventListener("click", () => {
    if (trackPolyline) {
      map.removeLayer(trackPolyline);
      trackPolyline = null;
    }
    closeModals();
  });

  document.getElementById("btnGeofence").addEventListener("click", () => {
    openModal("geofenceModal");
  });

  document.getElementById("btnSetHomeToFather").addEventListener("click", () => {
    if (!latestData || !latestData.latest) {
      alert("暂时还没有父亲的定位数据");
      return;
    }
    saveGeofence(latestData.latest.gcj_lat, latestData.latest.gcj_lng);
  });

  document.getElementById("btnSetHomeToCenter").addEventListener("click", () => {
    const c = map.getCenter();
    saveGeofence(c.lat, c.lng);
  });

  document.getElementById("btnLogout").addEventListener("click", () => {
    localStorage.removeItem(TOKEN_KEY);
    viewerToken = "";
    if (ws) ws.close();
    closeModals();
    showLogin();
  });

  // 每 30 秒刷新相对时间显示与兜底拉取
  setInterval(() => {
    if (viewerToken) {
      fetchLatest();
    }
  }, 30000);

  if (viewerToken) {
    bootWithToken(viewerToken);
  } else {
    showLogin();
  }
});
