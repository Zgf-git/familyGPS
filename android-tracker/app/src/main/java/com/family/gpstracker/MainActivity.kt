package com.family.gpstracker

import android.Manifest
import android.content.ComponentName
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.graphics.Typeface
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.PowerManager
import android.provider.Settings
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat

class MainActivity : AppCompatActivity() {

    private lateinit var prefs: Prefs
    private lateinit var statusTitle: TextView
    private lateinit var statusSubtitle: TextView
    private lateinit var btnCallFamily: Button
    private lateinit var adminPanel: LinearLayout

    private lateinit var inputServerUrl: EditText
    private lateinit var inputToken: EditText
    private lateinit var inputFamilyPhone: EditText
    private lateinit var inputInterval: EditText

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        prefs = Prefs(this)

        buildUi()
        refreshUi()

        if (prefs.trackingEnabled && prefs.isConfigured()) {
            LocationTrackingService.start(this)
        }
    }

    override fun onResume() {
        super.onResume()
        refreshUi()
    }

    private fun buildUi() {
        val scroll = ScrollView(this).apply {
            setBackgroundColor(Color.parseColor("#F5F7FA"))
        }

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(48, 84, 48, 64)
            gravity = Gravity.CENTER_HORIZONTAL
        }

        statusTitle = TextView(this).apply {
            textSize = 28f
            setTypeface(null, Typeface.BOLD)
            gravity = Gravity.CENTER
            setPadding(16, 24, 16, 12)
            // 防老人误触：长按标题才显示家属设置面板
            setOnLongClickListener {
                adminPanel.visibility =
                    if (adminPanel.visibility == View.VISIBLE) View.GONE else View.VISIBLE
                Toast.makeText(
                    this@MainActivity,
                    if (adminPanel.visibility == View.VISIBLE) "已打开家属设置" else "已隐藏家属设置",
                    Toast.LENGTH_SHORT
                ).show()
                true
            }
        }
        root.addView(statusTitle)

        statusSubtitle = TextView(this).apply {
            textSize = 15f
            setTextColor(Color.parseColor("#666666"))
            gravity = Gravity.CENTER
            setPadding(16, 0, 16, 40)
        }
        root.addView(statusSubtitle)

        btnCallFamily = Button(this).apply {
            text = "📞 一键拨打家属电话"
            textSize = 20f
            setTextColor(Color.WHITE)
            setBackgroundColor(Color.parseColor("#16A34A"))
            setPadding(24, 36, 24, 36)
            setOnClickListener {
                val phone = prefs.familyPhone
                if (phone.isBlank()) {
                    Toast.makeText(this@MainActivity, "家属尚未填写联系电话", Toast.LENGTH_SHORT).show()
                } else {
                    startActivity(Intent(Intent.ACTION_DIAL, Uri.parse("tel:$phone")))
                }
            }
        }
        root.addView(
            btnCallFamily,
            LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = 36 }
        )

        val hintText = TextView(this).apply {
            text = "提示：家属如需配置，请长按上方大标题"
            textSize = 12f
            setTextColor(Color.parseColor("#999999"))
            gravity = Gravity.CENTER
            setPadding(0, 8, 0, 24)
        }
        root.addView(hintText)

        // 家属隐藏设置面板（首次未配置时自动展开，配置好后默认隐藏防误触）
        adminPanel = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.WHITE)
            setPadding(36, 36, 36, 36)
            visibility = if (prefs.isConfigured()) View.GONE else View.VISIBLE
        }

        adminPanel.addView(makeLabel("服务器地址（例如 https://你的域名）"))
        inputServerUrl = makeEditText(prefs.serverUrl, "http://192.168.x.x:8080")
        adminPanel.addView(inputServerUrl)

        adminPanel.addView(makeLabel("设备密钥（DEVICE_TOKEN）"))
        inputToken = makeEditText(prefs.deviceToken, "填写 server/.env 里的 DEVICE_TOKEN")
        adminPanel.addView(inputToken)

        adminPanel.addView(makeLabel("家属联系电话（用于老人一键拨打）"))
        inputFamilyPhone = makeEditText(prefs.familyPhone, "例如 13800138000", InputType.TYPE_CLASS_PHONE)
        adminPanel.addView(inputFamilyPhone)

        adminPanel.addView(makeLabel("上报间隔（秒，建议 30 秒）"))
        inputInterval = makeEditText(
            prefs.intervalSeconds.toString(),
            "30",
            InputType.TYPE_CLASS_NUMBER
        )
        adminPanel.addView(inputInterval)

        val btnSaveAndStart = makeActionButton("保存配置并开启守护", "#0A84FF") {
            prefs.serverUrl = inputServerUrl.text.toString()
            prefs.deviceToken = inputToken.text.toString()
            prefs.familyPhone = inputFamilyPhone.text.toString()
            prefs.intervalSeconds = inputInterval.text.toString().toIntOrNull() ?: 30
            if (!prefs.isConfigured()) {
                Toast.makeText(this, "请填写服务器地址和设备密钥", Toast.LENGTH_SHORT).show()
                return@makeActionButton
            }
            prefs.trackingEnabled = true
            requestAllPermissions()
            LocationTrackingService.start(this)
            adminPanel.visibility = View.GONE
            refreshUi()
            Toast.makeText(this, "守护服务已启动", Toast.LENGTH_SHORT).show()
        }
        adminPanel.addView(btnSaveAndStart)

        val btnRequestPerm = makeActionButton("1. 授予定位与后台定位权限", "#475569") {
            requestAllPermissions()
        }
        adminPanel.addView(btnRequestPerm)

        val btnBattery = makeActionButton("2. 设置电池策略为“无限制”", "#475569") {
            requestIgnoreBatteryOptimizations()
        }
        adminPanel.addView(btnBattery)

        val btnXiaomiAutoStart = makeActionButton("3. 打开小米“自启动”设置", "#475569") {
            openXiaomiAutoStartSettings()
        }
        adminPanel.addView(btnXiaomiAutoStart)

        val btnStop = makeActionButton("暂停守护服务", "#DC2626") {
            prefs.trackingEnabled = false
            LocationTrackingService.stop(this)
            refreshUi()
            Toast.makeText(this, "已暂停守护", Toast.LENGTH_SHORT).show()
        }
        adminPanel.addView(btnStop)

        root.addView(
            adminPanel,
            LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        )

        scroll.addView(root)
        setContentView(scroll)
    }

    private fun makeLabel(text: String): TextView = TextView(this).apply {
        this.text = text
        textSize = 13f
        setTextColor(Color.parseColor("#334155"))
        setPadding(0, 16, 0, 6)
    }

    private fun makeEditText(
        value: String,
        hintText: String,
        inputType: Int = InputType.TYPE_CLASS_TEXT
    ): EditText = EditText(this).apply {
        setText(value)
        hint = hintText
        this.inputType = inputType
        textSize = 15f
    }

    private fun makeActionButton(title: String, colorHex: String, onClick: () -> Unit): Button {
        return Button(this).apply {
            text = title
            setTextColor(Color.WHITE)
            setBackgroundColor(Color.parseColor(colorHex))
            setOnClickListener { onClick() }
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { topMargin = 18 }
        }
    }

    private fun refreshUi() {
        if (prefs.trackingEnabled && prefs.isConfigured()) {
            statusTitle.text = "✅ 安全守护已开启"
            statusTitle.setTextColor(Color.parseColor("#15803D"))
        } else {
            statusTitle.text = "⚠️ 请家属完成配置"
            statusTitle.setTextColor(Color.parseColor("#B45309"))
        }
        statusSubtitle.text = prefs.lastReportStatus
        btnCallFamily.visibility = if (prefs.familyPhone.isNotBlank()) View.VISIBLE else View.GONE
    }

    private fun requestAllPermissions() {
        val perms = mutableListOf(
            Manifest.permission.ACCESS_FINE_LOCATION,
            Manifest.permission.ACCESS_COARSE_LOCATION
        )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            perms.add(Manifest.permission.POST_NOTIFICATIONS)
        }
        val missing = perms.filter {
            ContextCompat.checkSelfPermission(this, it) != PackageManager.PERMISSION_GRANTED
        }
        if (missing.isNotEmpty()) {
            ActivityCompat.requestPermissions(this, missing.toTypedArray(), 101)
            return
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q &&
            ContextCompat.checkSelfPermission(
                this,
                Manifest.permission.ACCESS_BACKGROUND_LOCATION
            ) != PackageManager.PERMISSION_GRANTED
        ) {
            Toast.makeText(this, "请在接下来的系统弹窗中选择“始终允许”定位", Toast.LENGTH_LONG).show()
            ActivityCompat.requestPermissions(
                this,
                arrayOf(Manifest.permission.ACCESS_BACKGROUND_LOCATION),
                102
            )
        }
    }

    private fun requestIgnoreBatteryOptimizations() {
        val pm = getSystemService(PowerManager::class.java)
        if (pm != null && !pm.isIgnoringBatteryOptimizations(packageName)) {
            try {
                val intent = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS).apply {
                    data = Uri.parse("package:$packageName")
                }
                startActivity(intent)
            } catch (_: Exception) {
                startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
            }
        } else {
            Toast.makeText(this, "已处于电池无限制白名单", Toast.LENGTH_SHORT).show()
        }
    }

    private fun openXiaomiAutoStartSettings() {
        val intents = listOf(
            Intent().setComponent(
                ComponentName(
                    "com.miui.securitycenter",
                    "com.miui.permcenter.autostart.AutoStartManagementActivity"
                )
            ),
            Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
                data = Uri.parse("package:$packageName")
            }
        )
        for (intent in intents) {
            try {
                startActivity(intent)
                return
            } catch (_: Exception) {
            }
        }
    }
}
