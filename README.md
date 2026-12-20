# 父亲安全守护定位系统 (Family GPS)

专为国内老人防走失场景设计的跨平台定位方案：
- **后端服务 (`server/`)**：纯 Rust (`Axum` + `SQLite` + `WebSocket`)，内置国内 **WGS-84 → GCJ-02 / BD-09** 坐标纠偏、历史轨迹存储、电子围栏告警、低电量/失联检测，支持 **iPhone Bark** 免费强提醒。
- **家属查看端 (`web/`)**：iPhone Safari 适配网页（支持「添加到主屏幕」），使用高德国内直连底图，支持实时位置、电量显示、历史轨迹回放、**一键唤起高德/百度/苹果地图导航**。
- **老人定位端 (`android-tracker/`)**：小米手机专用极简原生 Android App（无 Google 服务依赖、前台常驻服务、断网本地 SQLite 缓存补传、防误触界面），已配置 GitHub Actions 云端自动打包 APK。

---

## 一、快速本地运行与体验

1. 复制环境配置：
   ```powershell
   Copy-Item server\.env.example server\.env
   ```
   按需修改 `server/.env` 里的 `DEVICE_TOKEN` 和 `VIEWER_TOKEN`。

2. 启动 Rust 后端：
   ```powershell
   cd server
   cargo run
   ```
   浏览器打开 `http://127.0.0.1:8080`，输入 `VIEWER_TOKEN` 即可看到地图界面。

3. 运行模拟上报脚本（模拟父亲在外面散步）：
   ```powershell
   .\scripts\simulate_device.ps1
   ```

---

## 二、用 GitHub Actions 云端打包小米 APK

1. 在 GitHub 创建一个**私有仓库（Private）**，将本目录代码推送上去：
   ```powershell
   git init
   git add .
   git commit -m "Initial family GPS tracker"
   git branch -M main
   git remote add origin https://github.com/你的用户名/你的仓库名.git
   git push -u origin main
   ```
2. 打开 GitHub 仓库的 **Actions** 页面，点击 **Build Xiaomi Android APK**（如未自动触发，可点右侧 **Run workflow** 手动触发）。
3. 等待约 2~3 分钟构建完成后，在页面底部的 **Artifacts** 中下载 `father-gps-tracker-apk`，解压得到 `app-debug.apk`，传到父亲的小米手机安装。
4. 安装后请务必按 [`XIAOMI_KEEPALIVE_GUIDE.md`](./XIAOMI_KEEPALIVE_GUIDE.md) 完成小米防杀后台设置。

---

## 三、部署到公网（让手机在外面用 4G/5G 随时上报）

建议购买一台入门级国内轻量应用服务器（阿里云/腾讯云，约几十元/年），或使用你现有的 VPS：
1. 在服务器上编译或上传 `family-gps-server` 二进制和 `web/` 目录。
2. 用 `Caddy` 或 `Nginx` 反向代理到 `127.0.0.1:8080` 并开启 HTTPS（免费 Let's Encrypt 证书）。
3. 在父亲小米手机 App 里填入 `https://你的域名` 和 `DEVICE_TOKEN`。
4. 在你 iPhone Safari 打开 `https://你的域名`，点底部分享按钮 → **添加到主屏幕**，以后就像原生 App 一样一键打开查看。
5. （推荐）在 iPhone App Store 安装免费的 **Bark**，把 Bark 推送链接填进 `server/.env` 的 `BARK_URL`，即可在父亲离开安全区、手机低电量或失联时收到 iPhone 锁屏强提醒。
