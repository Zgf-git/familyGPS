param(
    [string]$ServerUrl = "http://127.0.0.1:8080",
    [string]$DeviceToken = "change-me-device-secret-2026"
)

# 模拟父亲从天安门附近向东散步 5 个点（WGS-84 坐标）
$points = @(
    @{ lat = 39.9042; lng = 116.4074; battery = 85; desc = "在家附近" },
    @{ lat = 39.9055; lng = 116.4102; battery = 84; desc = "走出约 300 米" },
    @{ lat = 39.9070; lng = 116.4145; battery = 82; desc = "走出约 700 米" },
    @{ lat = 39.9088; lng = 116.4210; battery = 19; desc = "超出 1000 米安全区 + 低电量" }
)

$headers = @{
    "Authorization" = "Bearer $DeviceToken"
    "Content-Type"  = "application/json"
}

foreach ($pt in $points) {
    $body = @{
        lat         = $pt.lat
        lng         = $pt.lng
        accuracy    = 12.5
        speed       = 1.2
        battery     = $pt.battery
        is_charging = $false
        provider    = "gps"
    } | ConvertTo-Json

    Write-Host "上报位置: $($pt.desc) ($($pt.lat), $($pt.lng)), 电量 $($pt.battery)%"
    $resp = Invoke-RestMethod -Uri "$ServerUrl/api/report" -Method Post -Headers $headers -Body $body
    Write-Host "响应: $($resp | ConvertTo-Json -Compress)"
    Start-Sleep -Seconds 2
}

Write-Host "模拟完成！现在打开 $ServerUrl 查看地图和轨迹。"
