package com.family.gpstracker

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.os.BatteryManager
import android.os.Build
import android.os.IBinder
import android.os.Looper
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.TimeUnit

class LocationTrackingService : Service(), LocationListener {

    companion object {
        private const val CHANNEL_ID = "family_gps_guard_channel"
        private const val NOTIFICATION_ID = 1001

        fun start(context: Context) {
            val intent = Intent(context, LocationTrackingService::class.java)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
        }

        fun stop(context: Context) {
            context.stopService(Intent(context, LocationTrackingService::class.java))
        }
    }

    private lateinit var prefs: Prefs
    private lateinit var queueDb: OfflineQueueDb
    private lateinit var locationManager: LocationManager
    private val httpClient = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(15, TimeUnit.SECONDS)
        .writeTimeout(15, TimeUnit.SECONDS)
        .build()

    private val worker: ScheduledExecutorService = Executors.newSingleThreadScheduledExecutor()
    private var lastSavedAtMs: Long = 0L

    override fun onCreate() {
        super.onCreate()
        prefs = Prefs(this)
        queueDb = OfflineQueueDb(this)
        locationManager = getSystemService(Context.LOCATION_SERVICE) as LocationManager

        createNotificationChannel()
        val notification = buildNotification("安全守护运行中，正在保护出行安全")
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(
                NOTIFICATION_ID,
                notification,
                ServiceInfo.FOREGROUND_SERVICE_TYPE_LOCATION
            )
        } else {
            startForeground(NOTIFICATION_ID, notification)
        }

        startLocationListeners()

        // 每 30 秒检查一次离线队列补传
        worker.scheduleWithFixedDelay(
            { flushQueue() },
            5,
            30,
            TimeUnit.SECONDS
        )
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        return START_STICKY
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onDestroy() {
        super.onDestroy()
        try {
            locationManager.removeUpdates(this)
        } catch (_: Exception) {
        }
        worker.shutdownNow()
        queueDb.close()
    }

    private fun startLocationListeners() {
        val hasFine = ContextCompat.checkSelfPermission(
            this,
            Manifest.permission.ACCESS_FINE_LOCATION
        ) == PackageManager.PERMISSION_GRANTED
        val hasCoarse = ContextCompat.checkSelfPermission(
            this,
            Manifest.permission.ACCESS_COARSE_LOCATION
        ) == PackageManager.PERMISSION_GRANTED

        if (!hasFine && !hasCoarse) {
            prefs.lastReportStatus = "缺少定位权限，请家属授权"
            return
        }

        val intervalMs = prefs.intervalSeconds * 1000L

        try {
            if (hasFine && locationManager.isProviderEnabled(LocationManager.GPS_PROVIDER)) {
                locationManager.requestLocationUpdates(
                    LocationManager.GPS_PROVIDER,
                    intervalMs,
                    5f,
                    this,
                    Looper.getMainLooper()
                )
            }
        } catch (_: Exception) {
        }

        try {
            if (locationManager.isProviderEnabled(LocationManager.NETWORK_PROVIDER)) {
                locationManager.requestLocationUpdates(
                    LocationManager.NETWORK_PROVIDER,
                    intervalMs,
                    15f,
                    this,
                    Looper.getMainLooper()
                )
            }
        } catch (_: Exception) {
        }

        // 启动时先尝试拿一次最近已知位置，尽快让家属看到
        try {
            val lastGps = if (hasFine) locationManager.getLastKnownLocation(LocationManager.GPS_PROVIDER) else null
            val lastNet = locationManager.getLastKnownLocation(LocationManager.NETWORK_PROVIDER)
            val best = chooseBetterLocation(lastGps, lastNet)
            if (best != null) {
                handleLocation(best, force = true)
            }
        } catch (_: Exception) {
        }
    }

    private fun chooseBetterLocation(a: Location?, b: Location?): Location? {
        if (a == null) return b
        if (b == null) return a
        return if (a.time >= b.time) a else b
    }

    override fun onLocationChanged(location: Location) {
        handleLocation(location, force = false)
    }

    private fun handleLocation(location: Location, force: Boolean) {
        val nowMs = System.currentTimeMillis()
        val minIntervalMs = prefs.intervalSeconds * 1000L
        if (!force && nowMs - lastSavedAtMs < (minIntervalMs * 0.7).toLong()) {
            return
        }
        lastSavedAtMs = nowMs

        val (battery, charging) = readBatteryInfo()
        val recordedAtSec = if (location.time > 0) location.time / 1000L else nowMs / 1000L

        worker.execute {
            queueDb.enqueue(
                lat = location.latitude,
                lng = location.longitude,
                accuracy = location.accuracy,
                speed = location.speed,
                battery = battery,
                isCharging = charging,
                provider = location.provider ?: "unknown",
                recordedAt = recordedAtSec
            )
            flushQueue()
        }
    }

    private fun flushQueue() {
        if (!prefs.isConfigured()) {
            prefs.lastReportStatus = "未配置服务器地址或密钥"
            return
        }

        while (true) {
            val batch = queueDb.peekBatch(50)
            if (batch.isEmpty()) break

            val arr = JSONArray()
            batch.forEach { arr.put(it.toJson()) }
            val payload = JSONObject().put("points", arr).toString()

            val url = "${prefs.serverUrl}/api/report"
            val req = Request.Builder()
                .url(url)
                .addHeader("Authorization", "Bearer ${prefs.deviceToken}")
                .post(payload.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()

            try {
                val ok = httpClient.newCall(req).execute().use { resp ->
                    if (resp.isSuccessful) {
                        queueDb.deleteUpTo(batch.last().id)
                        val timeStr = SimpleDateFormat("HH:mm:ss", Locale.CHINA).format(Date())
                        prefs.lastReportStatus = "上次上报成功：$timeStr"
                        true
                    } else {
                        prefs.lastReportStatus = "上报失败 (HTTP ${resp.code})"
                        false
                    }
                }
                if (!ok) break
            } catch (e: Exception) {
                prefs.lastReportStatus = "网络异常，已本地缓存 (${batch.size}条)"
                break
            }
        }
    }

    private fun readBatteryInfo(): Pair<Int, Boolean> {
        val intent = registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        if (intent == null) return -1 to false
        val level = intent.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)
        val scale = intent.getIntExtra(BatteryManager.EXTRA_SCALE, 100)
        val status = intent.getIntExtra(BatteryManager.EXTRA_STATUS, -1)
        val pct = if (level >= 0 && scale > 0) (level * 100 / scale) else -1
        val charging = status == BatteryManager.BATTERY_STATUS_CHARGING ||
            status == BatteryManager.BATTERY_STATUS_FULL
        return pct to charging
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                CHANNEL_ID,
                "父亲安全守护服务",
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = "保持后台定位，防止老人走失"
                setShowBadge(false)
            }
            val nm = getSystemService(NotificationManager::class.java)
            nm?.createNotificationChannel(channel)
        }
    }

    private fun buildNotification(text: String): Notification {
        val pi = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        )
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setContentTitle("安全守护已开启")
            .setContentText(text)
            .setSmallIcon(android.R.drawable.ic_menu_mylocation)
            .setOngoing(true)
            .setContentIntent(pi)
            .build()
    }
}
