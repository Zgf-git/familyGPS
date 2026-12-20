package com.family.gpstracker

import android.content.Context

class Prefs(context: Context) {
    private val sp = context.getSharedPreferences("family_gps_prefs", Context.MODE_PRIVATE)

    var serverUrl: String
        get() = sp.getString("server_url", "") ?: ""
        set(value) = sp.edit().putString("server_url", value.trim().trimEnd('/')).apply()

    var deviceToken: String
        get() = sp.getString("device_token", "") ?: ""
        set(value) = sp.edit().putString("device_token", value.trim()).apply()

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

    fun isConfigured(): Boolean = serverUrl.isNotBlank() && deviceToken.isNotBlank()
}
