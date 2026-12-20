package com.family.gpstracker

import android.content.Context

class Prefs(context: Context) {
    private val sp = context.getSharedPreferences("family_gps_prefs", Context.MODE_PRIVATE)

    /** "elder" = 被监管者（父亲端）, "guardian" = 监管者（家属端） */
    var role: String
        get() = sp.getString("role", "") ?: ""
        set(value) = sp.edit().putString("role", value.trim()).apply()

    var serverUrl: String
        get() = sp.getString("server_url", "") ?: ""
        set(value) {
            var cleaned = value.trim().trimEnd('/')
            if (cleaned.isNotEmpty() && !cleaned.startsWith("http://") && !cleaned.startsWith("https://")) {
                cleaned = if (cleaned.contains(":") || cleaned.first().isDigit()) {
                    "http://$cleaned"
                } else {
                    "https://$cleaned"
                }
            }
            sp.edit().putString("server_url", cleaned).apply()
        }

    var deviceToken: String
        get() = sp.getString("device_token", "") ?: ""
        set(value) = sp.edit().putString("device_token", value.trim()).apply()

    var viewerToken: String
        get() = sp.getString("viewer_token", "") ?: ""
        set(value) = sp.edit().putString("viewer_token", value.trim()).apply()

    var familyPhone: String
        get() = sp.getString("family_phone", "") ?: ""
        set(value) = sp.edit().putString("family_phone", value.trim()).apply()

    var intervalSeconds: Int
        get() = sp.getInt("interval_seconds", 30).coerceIn(10, 600)
        set(value) = sp.edit().putInt("interval_seconds", value.coerceIn(10, 600)).apply()

    var trackingEnabled: Boolean
        get() = sp.getBoolean("tracking_enabled", false)
        set(value) = sp.edit().putBoolean("tracking_enabled", value).apply()

    var lastReportStatus: String
        get() = sp.getString("last_report_status", "尚未上报") ?: "尚未上报"
        set(value) = sp.edit().putString("last_report_status", value).apply()

    fun isElderConfigured(): Boolean = serverUrl.isNotBlank() && deviceToken.isNotBlank()

    fun isGuardianConfigured(): Boolean = serverUrl.isNotBlank() && viewerToken.isNotBlank()

    fun isConfigured(): Boolean = isElderConfigured() || isGuardianConfigured()

    /**
     * 如果该 APK 在打包时已内置父亲端服务器与密钥（通过 GitHub Secrets 注入），
     * 首次安装打开时自动完成零配置初始化，无需手动填任何网址或 Token。
     */
    fun applyPreconfiguredDefaultsIfNeeded(): Boolean {
        if (isConfigured()) return false
        if (BuildConfig.DEFAULT_DEVICE_TOKEN.isBlank()) return false
        role = "elder"
        serverUrl = BuildConfig.DEFAULT_SERVER_URL
        deviceToken = BuildConfig.DEFAULT_DEVICE_TOKEN
        if (BuildConfig.DEFAULT_FAMILY_PHONE.isNotBlank()) {
            familyPhone = BuildConfig.DEFAULT_FAMILY_PHONE
        }
        trackingEnabled = true
        return true
    }
}
