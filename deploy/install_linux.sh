#!/usr/bin/env bash
set -euo pipefail

echo "=== 父亲安全守护系统 - Linux 云服务器一键部署 ==="

if [ ! -f "server/.env" ]; then
  cp server/.env.example server/.env
  DEV_TOK=$(head -c 24 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' | head -c 24)
  VIEW_TOK=$(head -c 24 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' | head -c 24)
  sed -i "s/^DEVICE_TOKEN=.*/DEVICE_TOKEN=${DEV_TOK}/" server/.env
  sed -i "s/^VIEWER_TOKEN=.*/VIEWER_TOKEN=${VIEW_TOK}/" server/.env
  echo "已自动生成随机安全密钥并写入 server/.env："
  echo "  DEVICE_TOKEN (填到父亲小米手机): ${DEV_TOK}"
  echo "  VIEWER_TOKEN (填到你 iPhone 网页): ${VIEW_TOK}"
fi

read -rp "请输入已解析到本服务器的域名（如暂无域名直接回车用 IP:8080 测试）: " DOMAIN

if ! command -v docker >/dev/null 2>&1; then
  echo "未检测到 Docker，正在安装..."
  curl -fsSL https://get.docker.com | sh
  systemctl enable --now docker
fi

if [ -n "${DOMAIN}" ]; then
  echo "GPS_DOMAIN=${DOMAIN}" > .env
  export GPS_DOMAIN="${DOMAIN}"
  docker compose up -d --build
  echo ""
  echo "部署完成！请打开: https://${DOMAIN}"
else
  # 无域名模式：仅启动 gps-server 并暴露 8080
  docker build -t family-gps-server .
  docker rm -f family-gps-server >/dev/null 2>&1 || true
  mkdir -p server/data
  docker run -d --name family-gps-server --restart unless-stopped \
    --env-file server/.env \
    -e BIND_ADDR=0.0.0.0:8080 \
    -e DB_PATH=/app/data/gps.db \
    -e WEB_DIR=/app/web \
    -v "$(pwd)/server/data:/app/data" \
    -p 8080:8080 \
    family-gps-server
  echo ""
  echo "部署完成！请使用 http://你的服务器公网IP:8080 访问（正式使用建议配域名开启 HTTPS）。"
fi
