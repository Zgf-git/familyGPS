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
import android.os.Handler
import android.os.Looper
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
    private lateinit var elderFieldsBox: LinearLayout
    private lateinit var guardianFieldsBox: LinearLayout

    private lateinit var btnRoleElder: Button
    private lateinit var btnRoleGuardian: Button
    private lateinit var inputServerUrl: EditText
    private lateinit var inputDeviceToken: EditText
    private lateinit var inputViewerToken: EditText
    private lateinit var inputFamilyPhone: EditText
    private lateinit var inputInterval: EditText

    private var selectedRole: String = "elder"
    private val uiHandler = Handler(Looper.getMainLooper())
    private val refreshTicker = object : Runnable {
        override fun run() {
            refreshUi()
            uiHandler.postDelayed(this, 3000)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        prefs = Prefs(this)

        val autoConfigured = prefs.applyPreconfiguredDefaultsIfNeeded()

        val forceSetup = intent.getBooleanExtra("force_setup", false)
        // 如果已配置为监管者（家属端），打开 App 直接进入地图查看页
        if (!forceSetup && prefs.role == "guardian" && prefs.isGuardianConfigured()) {
            startActivity(Intent(this, GuardianWebActivity::class.java))
            finish()
            return
        }

        selectedRole = if (prefs.role == "guardian") "guardian" else "elder"

        buildUi(forceSetup)
        updateRoleTabUi()
        refreshUi()

        if (prefs.role != "guardian" && prefs.trackingEnabled && prefs.isElderConfigured()) {
            if (autoConfigured || !hasLocationPermission()) {
                requestAllPermissions()
            }
            LocationTrackingService.start(this)
            LocationTrackingService.reportNow(this)
        }
    }

    private fun hasLocationPermission(): Boolean {
        val fine = ContextCompat.checkSelfPermission(
            this,
            Manifest.permission.ACCESS_FINE_LOCATION
        ) == PackageManager.PERMISSION_GRANTED
        val coarse = ContextCompat.checkSelfPermission(
            this,
            Manifest.permission.ACCESS_COARSE_LOCATION
        ) == PackageManager.PERMISSION_GRANTED
        return fine || coarse
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == 101 && hasLocationPermission()) {
            // 拿到前台定位权限后，自动续请后台“始终允许”权限并立刻启动上报
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q &&
                ContextCompat.checkSelfPermission(
                    this,
                    Manifest.permission.ACCESS_BACKGROUND_LOCATION
                ) != PackageManager.PERMISSION_GRANTED
            ) {
                Toast.makeText(this, "请在接下来的弹窗中选择“始终允许”定位", Toast.LENGTH_LONG).show()
                ActivityCompat.requestPermissions(
                    this,
                    arrayOf(Manifest.permission.ACCESS_BACKGROUND_LOCATION),
                    102
                )
            }
            if (prefs.role != "guardian" && prefs.trackingEnabled && prefs.isElderConfigured()) {
                LocationTrackingService.start(this)
                LocationTrackingService.reportNow(this)
            }
        } else if (requestCode == 102 && prefs.role != "guardian" && prefs.trackingEnabled && prefs.isElderConfigured()) {
            LocationTrackingService.start(this)
            LocationTrackingService.reportNow(this)
        }
    }

    override fun onResume() {
        super.onResume()
        refreshUi()
        uiHandler.removeCallbacks(refreshTicker)
        uiHandler.postDelayed(refreshTicker, 3000)
    }

    override fun onPause() {
        super.onPause()
        uiHandler.removeCallbacks(refreshTicker)
    }

    private fun buildUi(forceSetup: Boolean) {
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
            // 防老人误触：长按标题 1 秒才显示/隐藏家属设置面板
            setOnLongClickListener {
                adminPanel.visibility =
                    if (adminPanel.visibility == View.VISIBLE) View.GONE else View.VISIBLE
                Toast.makeText(
                    this@MainActivity,
                    if (adminPanel.visibility == View.VISIBLE) "已打开设置面板" else "已隐藏设置面板",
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
            text = "提示：家属如需配置，请按住上方大标题 1 秒不松手"
            textSize = 12f
            setTextColor(Color.parseColor("#999999"))
            gravity = Gravity.CENTER
            setPadding(0, 8, 0, 24)
        }
        root.addView(hintText)

        // 家属隐藏设置面板（首次未配置或主动切换时自动展开，父亲端配置后默认隐藏防误触）
        adminPanel = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.WHITE)
            setPadding(36, 36, 36, 36)
            visibility = if (forceSetup || !prefs.isConfigured()) View.VISIBLE else View.GONE
        }

        adminPanel.addView(makeLabel("选择本手机角色"))
        val roleRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            layoutParams = LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply { bottomMargin = 16 }
        }
        btnRoleElder = Button(this).apply {
            text = "👴 被监管者(父亲)"
            textSize = 13f
            setOnClickListener {
                selectedRole = "elder"
                updateRoleTabUi()
            }
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
                .apply { marginEnd = 8 }
        }
        btnRoleGuardian = Button(this).apply {
            text = "👨‍👩‍👧 监管者(家属)"
            textSize = 13f
            setOnClickListener {
                selectedRole = "guardian"
                updateRoleTabUi()
            }
            layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f)
                .apply { marginStart = 8 }
        }
        roleRow.addView(btnRoleElder)
        roleRow.addView(btnRoleGuardian)
        adminPanel.addView(roleRow)

        adminPanel.addView(makeLabel("服务器地址（例如 https://resetcodex.xyz 或 http://IP:8080）"))
        inputServerUrl = makeEditText(prefs.serverUrl, "https://resetcodex.xyz")
        adminPanel.addView(inputServerUrl)

        // --- 父亲端（被监管者）专属配置 ---
        elderFieldsBox = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
        }
        elderFieldsBox.addView(makeLabel("设备密钥（DEVICE_TOKEN）"))
        inputDeviceToken = makeEditText(prefs.deviceToken, "填写服务器 server/.env 里的 DEVICE_TOKEN")
        elderFieldsBox.addView(inputDeviceToken)

        elderFieldsBox.addView(makeLabel("家属联系电话（用于父亲一键拨打）"))
        inputFamilyPhone = makeEditText(prefs.familyPhone, "例如 13800138000", InputType.TYPE_CLASS_PHONE)
        elderFieldsBox.addView(inputFamilyPhone)

        elderFieldsBox.addView(makeLabel("移动上报间隔（秒，建议 30 秒；静止每 2 分钟自动发心跳）"))
        inputInterval = makeEditText(
            prefs.intervalSeconds.toString(),
            "30",
            InputType.TYPE_CLASS_NUMBER
        )
        elderFieldsBox.addView(inputInterval)

        val btnSaveElder = makeActionButton("保存配置并开启父亲守护", "#0A84FF") {
            prefs.role = "elder"
            prefs.serverUrl = inputServerUrl.text.toString()
            prefs.deviceToken = inputDeviceToken.text.toString()
            prefs.familyPhone = inputFamilyPhone.text.toString()
            prefs.intervalSeconds = inputInterval.text.toString().toIntOrNull() ?: 30
            if (!prefs.isElderConfigured()) {
                Toast.makeText(this, "请填写服务器地址和 DEVICE_TOKEN", Toast.LENGTH_SHORT).show()
                return@makeActionButton
            }
            prefs.trackingEnabled = true
            requestAllPermissions()
            LocationTrackingService.start(this)
            LocationTrackingService.reportNow(this)
            adminPanel.visibility = View.GONE
            refreshUi()
            Toast.makeText(this, "守护服务已启动并正在上报", Toast.LENGTH_SHORT).show()
        }
        elderFieldsBox.addView(btnSaveElder)

        val btnReportNow = makeActionButton("📡 立即手动上报测试", "#0284C7") {
            prefs.serverUrl = inputServerUrl.text.toString()
            prefs.deviceToken = inputDeviceToken.text.toString()
            if (!prefs.isElderConfigured()) {
                Toast.makeText(this, "请先填写服务器地址和 DEVICE_TOKEN", Toast.LENGTH_SHORT).show()
                return@makeActionButton
            }
            LocationTrackingService.reportNow(this)
            Toast.makeText(this, "已触发立即上报，请观察上方状态", Toast.LENGTH_SHORT).show()
        }
        elderFieldsBox.addView(btnReportNow)

        elderFieldsBox.addView(makeActionButton("1. 授予定位与后台定位权限", "#475569") {
            requestAllPermissions()
        })
        elderFieldsBox.addView(makeActionButton("2. 设置电池策略为“无限制”", "#475569") {
            requestIgnoreBatteryOptimizations()
        })
        elderFieldsBox.addView(makeActionButton("3. 打开小米“自启动”设置", "#475569") {
            openXiaomiAutoStartSettings()
        })
        elderFieldsBox.addView(makeActionButton("暂停守护服务", "#DC2626") {
            prefs.trackingEnabled = false
            LocationTrackingService.stop(this)
            refreshUi()
            Toast.makeText(this, "已暂停守护", Toast.LENGTH_SHORT).show()
        })
        adminPanel.addView(elderFieldsBox)

        // --- 家属端（监管者）专属配置 ---
        guardianFieldsBox = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
        }
        guardianFieldsBox.addView(makeLabel("家属查看密钥（VIEWER_TOKEN）"))
        inputViewerToken = makeEditText(prefs.viewerToken, "填写服务器 server/.env 里的 VIEWER_TOKEN")
        guardianFieldsBox.addView(inputViewerToken)

        val btnEnterGuardian = makeActionButton("进入监管者实时地图（查看位置与距离）", "#7C3AED") {
            prefs.role = "guardian"
            prefs.trackingEnabled = false
            LocationTrackingService.stop(this)
            prefs.serverUrl = inputServerUrl.text.toString()
            prefs.viewerToken = inputViewerToken.text.toString()
            if (!prefs.isGuardianConfigured()) {
                Toast.makeText(this, "请填写服务器地址和 VIEWER_TOKEN", Toast.LENGTH_SHORT).show()
                return@makeActionButton
            }
            startActivity(Intent(this, GuardianWebActivity::class.java))
            finish()
        }
        guardianFieldsBox.addView(btnEnterGuardian)
        adminPanel.addView(guardianFieldsBox)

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

    private fun updateRoleTabUi() {
        val isElder = selectedRole == "elder"
        btnRoleElder.setBackgroundColor(Color.parseColor(if (isElder) "#0A84FF" else "#E2E8F0"))
        btnRoleElder.setTextColor(if (isElder) Color.WHITE else Color.parseColor("#334155"))
        btnRoleGuardian.setBackgroundColor(Color.parseColor(if (!isElder) "#7C3AED" else "#E2E8F0"))
        btnRoleGuardian.setTextColor(if (!isElder) Color.WHITE else Color.parseColor("#334155"))
        elderFieldsBox.visibility = if (isElder) View.VISIBLE else View.GONE
        guardianFieldsBox.visibility = if (isElder) View.GONE else View.VISIBLE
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
        if (prefs.role != "guardian" && prefs.trackingEnabled && prefs.isElderConfigured()) {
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
