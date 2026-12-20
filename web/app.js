const TOKEN_KEY = "family_gps_viewer_token";

let viewerToken = localStorage.getItem(TOKEN_KEY) || "";
let map = null;
let streetLayer = null;
let satelliteLayer = null;
let isSatellite = false;
let fatherMarker = null;
let accuracyCircle = null;
let meMarker = null;
let myWgsPos = null; // { lat, lng }
let myGcjPos = null; // { lat, lng }
let safeZoneLayers = [];
let trackPolyline = null;
let latestData = null;
let ws = null;
let hasCenteredOnce = false;
let isPickingOnMap = false;

// --- 前端 WGS-84 -> GCJ-02 纠偏（用于把监管者自己的 GPS 坐标准确画在高德底图上） ---
function _outOfChina(lat, lng) {
  return lng < 72.004 || lng > 137.8347 || lat < 0.8293 || lat > 55.8271;
}
function _tLat(x, y) {
  let ret = -100.0 + 2.0 * x + 3.0 * y + 0.2 * y * y + 0.1 * x * y + 0.2 * Math.sqrt(Math.abs(x));
  ret += ((20.0 * Math.sin(6.0 * x * Math.PI) + 20.0 * Math.sin(2.0 * x * Math.PI)) * 2.0) / 3.0;
  ret += ((20.0 * Math.sin(y * Math.PI) + 40.0 * Math.sin((y / 3.0) * Math.PI)) * 2.0) / 3.0;
  ret += ((160.0 * Math.sin((y / 12.0) * Math.PI) + 320 * Math.sin((y * Math.PI) / 30.0)) * 2.0) / 3.0;
  return ret;
}
function _tLng(x, y) {
  let ret = 300.0 + x + 2.0 * y + 0.1 * x * x + 0.1 * x * y + 0.1 * Math.sqrt(Math.abs(x));
  ret += ((20.0 * Math.sin(6.0 * x * Math.PI) + 20.0 * Math.sin(2.0 * x * Math.PI)) * 2.0) / 3.0;
  ret += ((20.0 * Math.sin(x * Math.PI) + 40.0 * Math.sin((x / 3.0) * Math.PI)) * 2.0) / 3.0;
  ret += ((150.0 * Math.sin((x / 12.0) * Math.PI) + 300.0 * Math.sin((x / 30.0) * Math.PI)) * 2.0) / 3.0;
  return ret;
}
function wgs84ToGcj02(lat, lng) {
  if (_outOfChina(lat, lng)) return { lat, lng };
  const a = 6378245.0;
  const ee = 0.00669342162296594323;
  let dLat = _tLat(lng - 105.0, lat - 35.0);
  let dLng = _tLng(lng - 105.0, lat - 35.0);
  const radLat = (lat / 180.0) * Math.PI;
  let magic = Math.sin(radLat);
  magic = 1 - ee * magic * magic;
  const sqrtMagic = Math.sqrt(magic);
  dLat = (dLat * 180.0) / (((a * (1 - ee)) / (magic * sqrtMagic)) * Math.PI);
  dLng = (dLng * 180.0) / ((a / sqrtMagic) * Math.cos(radLat) * Math.PI);
  return { lat: lat + dLat, lng: lng + dLng };
}

function haversineMeters(lat1, lng1, lat2, lng2) {
  const R = 6371000;
  const toRad = (d) => (d * Math.PI) / 180;
  const dLat = toRad(lat2 - lat1);
  const dLng = toRad(lng2 - lng1);
  const a =
    Math.sin(dLat / 2) ** 2 +
    Math.cos(toRad(lat1)) * Math.cos(toRad(lat2)) * Math.sin(dLng / 2) ** 2;
  return R * 2 * Math.atan2(Math.sqrt(a), Math.sqrt(1 - a));
}

function updateMyDistanceUi() {
  const el = document.getElementById("myDistanceText");
  if (!el) return;
  if (!myWgsPos || !latestData || !latestData.latest) {
    el.textContent = "距我：--";
    return;
  }
  const d = haversineMeters(
    myWgsPos.lat,
    myWgsPos.lng,
    latestData.latest.wgs_lat,
    latestData.latest.wgs_lng
  );
  el.textContent = `距我：${formatDistance(d)}`;
}

function startViewerLocationWatch() {
  if (!navigator.geolocation) return;
  navigator.geolocation.watchPosition(
    (pos) => {
      const lat = pos.coords.latitude;
      const lng = pos.coords.longitude;
      myWgsPos = { lat, lng };
      myGcjPos = wgs84ToGcj02(lat, lng);
      const latlng = [myGcjPos.lat, myGcjPos.lng];
      if (!meMarker) {
        const icon = L.divIcon({
          className: "",
          html: `<div class="me-marker">我</div>`,
          iconSize: [null, 24],
          iconAnchor: [16, 12],
        });
        meMarker = L.marker(latlng, { icon }).addTo(map);
      } else {
        meMarker.setLatLng(latlng);
      }
      updateMyDistanceUi();
    },
    () => {
      // 未授权或非 HTTPS 时静默跳过
    },
    { enableHighAccuracy: true, maximumAge: 15000, timeout: 15000 }
  );
}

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

  // 支持在地图上点击选点添加安全区
  map.on("click", async (e) => {
    if (!isPickingOnMap) return;
    exitPickMode();
    const nameInput = document.getElementById("zoneNameInput");
    const defaultName = nameInput.value.trim() || `安全区 ${(latestData?.safe_zones?.length || 0) + 1}`;
    const name = prompt("给这个安全区起个名字（例如：家、公园、菜市场）：", defaultName);
    if (name === null) return;
    await addSafeZone(name.trim() || defaultName, e.latlng.lat, e.latlng.lng);
  });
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

function escapeHtml(str) {
  return String(str)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function renderSafeZones(zones) {
  safeZoneLayers.forEach((layer) => map.removeLayer(layer));
  safeZoneLayers = [];

  const listEl = document.getElementById("zoneList");
  if (!zones || zones.length === 0) {
    listEl.innerHTML = `<div style="font-size:13px;color:#636366;">暂未设置安全区，请在下方添加。</div>`;
    return;
  }

  listEl.innerHTML = zones
    .map(
      (z) => `
      <div class="zone-item">
        <div class="zone-item-info">
          <div class="zone-item-title">🏠 ${escapeHtml(z.name)}</div>
          <div class="zone-item-sub">半径 ${Math.round(z.radius_m)} 米</div>
        </div>
        <div class="zone-item-btns">
          <button class="mini-btn" onclick="focusZone(${z.gcj_lat}, ${z.gcj_lng})">查看</button>
          <button class="mini-btn danger" onclick="deleteSafeZone(${z.id}, '${escapeHtml(z.name)}')">删除</button>
        </div>
      </div>
    `
    )
    .join("");

  zones.forEach((z) => {
    const pos = [z.gcj_lat, z.gcj_lng];
    const icon = L.divIcon({
      className: "",
      html: `<div class="home-marker">${escapeHtml(z.name)}</div>`,
      iconSize: [null, 24],
      iconAnchor: [24, 12],
    });
    const marker = L.marker(pos, { icon }).addTo(map);
    const circle = L.circle(pos, {
      radius: z.radius_m,
      color: "#30d158",
      fillColor: "#30d158",
      fillOpacity: 0.08,
      weight: 2,
      dashArray: "6, 6",
    }).addTo(map);
    safeZoneLayers.push(marker, circle);
  });
}

function focusZone(lat, lng) {
  closeModals();
  map.setView([lat, lng], 16);
}

function renderLatest(data) {
  latestData = data;
  renderSafeZones(data.safe_zones || []);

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
    safeBadge.textContent = data.matched_zone_name
      ? `✓ 在【${data.matched_zone_name}】内`
      : "✓ 安全区内";
  }

  const batText = loc.battery >= 0 ? `${loc.battery}%${loc.is_charging ? " ⚡" : ""}` : "--%";
  batteryBadge.textContent = `🔋 ${batText}`;
  batteryBadge.className = loc.battery >= 0 && loc.battery <= 20 && !loc.is_charging ? "pill low-bat" : "pill";

  updateTimeText.textContent = `更新：${formatTimeAgo(loc.recorded_at)}`;
  updateMyDistanceUi();
  const nearestLabel = data.nearest_zone_name ? `距【${data.nearest_zone_name}】` : "距最近安全区";
  distanceText.textContent = `${nearestLabel}：${formatDistance(data.distance_from_home_m)}`;
  accuracyText.textContent = `精度：±${Math.round(loc.accuracy || 0)}米 (${loc.provider})`;

  if (data.in_safe_zone === false) {
    alertBanner.style.display = "block";
    alertBanner.textContent = `⚠️ 注意：父亲已离开所有安全区，${nearestLabel} ${formatDistance(data.distance_from_home_m)}！`;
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

function enterPickMode() {
  isPickingOnMap = true;
  closeModals();
  document.getElementById("pickBanner").style.display = "flex";
}

function exitPickMode() {
  isPickingOnMap = false;
  document.getElementById("pickBanner").style.display = "none";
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

async function addSafeZone(name, gcjLat, gcjLng) {
  const radius = Number(document.getElementById("safeRadiusInput").value) || 500;
  const resp = await fetch("/api/safe-zones", {
    method: "POST",
    headers: authHeaders(),
    body: JSON.stringify({
      name,
      lat: gcjLat,
      lng: gcjLng,
      coord_type: "gcj02",
      radius_m: radius,
    }),
  });
  if (resp.ok) {
    document.getElementById("zoneNameInput").value = "";
    document.getElementById("addressSearchInput").value = "";
    document.getElementById("searchResults").innerHTML = "";
    await fetchLatest();
    map.setView([gcjLat, gcjLng], 16);
    closeModals();
    alert(`已添加安全区【${name}】（半径 ${radius} 米）`);
  }
}

async function deleteSafeZone(id, name) {
  if (!confirm(`确定删除安全区【${name}】吗？`)) return;
  const resp = await fetch(`/api/safe-zones/${id}`, {
    method: "DELETE",
    headers: authHeaders(),
  });
  if (resp.ok) {
    await fetchLatest();
  }
}

async function searchAddress() {
  const q = document.getElementById("addressSearchInput").value.trim();
  const box = document.getElementById("searchResults");
  if (!q) {
    box.innerHTML = `<div style="font-size:12px;color:#636366;">请先输入城市+小区或公园名称</div>`;
    return;
  }
  box.innerHTML = `<div style="font-size:12px;color:#636366;">搜索中...</div>`;
  try {
    const resp = await fetch(`/api/geocode?q=${encodeURIComponent(q)}`, { headers: authHeaders() });
    const data = await resp.json();
    if (!data.results || data.results.length === 0) {
      box.innerHTML = `<div style="font-size:12px;color:#636366;">未搜到匹配地址，建议直接用下方“在地图上点击选位置”更精准！</div>`;
      return;
    }
    box.innerHTML = "";
    data.results.forEach((item) => {
      const btn = document.createElement("button");
      btn.className = "search-result-item";
      btn.textContent = `📍 ${item.name}`;
      btn.addEventListener("click", () => {
        const customName = document.getElementById("zoneNameInput").value.trim() || q;
        addSafeZone(customName, item.gcj_lat, item.gcj_lng);
      });
      box.appendChild(btn);
    });
  } catch {
    box.innerHTML = `<div style="font-size:12px;color:#ff3b30;">搜索失败，建议直接用“在地图上点击选位置”。</div>`;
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

  document.getElementById("btnCenterBoth").addEventListener("click", () => {
    if (!myGcjPos) {
      startViewerLocationWatch();
      alert("正在获取你（监管者）的手机位置…\n（注：需要通过 https:// 访问并允许浏览器定位权限）");
      return;
    }
    if (latestData && latestData.latest) {
      const bounds = L.latLngBounds([
        [myGcjPos.lat, myGcjPos.lng],
        [latestData.latest.gcj_lat, latestData.latest.gcj_lng],
      ]);
      map.fitBounds(bounds, { padding: [70, 120] });
    } else {
      map.setView([myGcjPos.lat, myGcjPos.lng], 16);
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
    window.location.href = `iosamap://path?sourceApplication=familygps&dlat=${loc.gcj_lat}&dlon=${loc.gcj_lng}&dname=${encodeURIComponent("父亲位置")}&dev=0&t=0`;
  });

  document.getElementById("navBaidu").addEventListener("click", () => {
    const loc = latestData.latest;
    window.location.href = `baidumap://map/direction?destination=latlng:${loc.bd_lat},${loc.bd_lng}|name:${encodeURIComponent("父亲位置")}&coord_type=bd09ll&mode=driving&src=ios.familygps`;
  });

  document.getElementById("navApple").addEventListener("click", () => {
    const loc = latestData.latest;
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

  document.getElementById("btnSearchAddress").addEventListener("click", searchAddress);
  document.getElementById("btnPickOnMap").addEventListener("click", enterPickMode);
  document.getElementById("btnCancelPick").addEventListener("click", exitPickMode);

  document.getElementById("btnSetHomeToFather").addEventListener("click", () => {
    if (!latestData || !latestData.latest) {
      alert("暂时还没有父亲的定位数据");
      return;
    }
    const name = document.getElementById("zoneNameInput").value.trim() || "家";
    addSafeZone(name, latestData.latest.gcj_lat, latestData.latest.gcj_lng);
  });

  document.getElementById("btnLogout").addEventListener("click", () => {
    localStorage.removeItem(TOKEN_KEY);
    viewerToken = "";
    if (ws) ws.close();
    closeModals();
    showLogin();
  });

  setInterval(() => {
    if (viewerToken) {
      fetchLatest();
    }
  }, 30000);

  // 支持安卓监管者 App 通过 ?token=... 自动登录
  const urlParams = new URLSearchParams(window.location.search);
  const urlToken = urlParams.get("token");
  if (urlToken) {
    viewerToken = urlToken.trim();
    localStorage.setItem(TOKEN_KEY, viewerToken);
    window.history.replaceState({}, document.title, window.location.pathname);
  }

  startViewerLocationWatch();

  if (viewerToken) {
    bootWithToken(viewerToken);
  } else {
    showLogin();
  }
});
