package com.family.gpstracker

import android.content.ContentValues
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import org.json.JSONObject

data class QueuedPoint(
    val id: Long,
    val lat: Double,
    val lng: Double,
    val accuracy: Float,
    val speed: Float,
    val battery: Int,
    val isCharging: Boolean,
    val provider: String,
    val recordedAt: Long
) {
    fun toJson(): JSONObject = JSONObject().apply {
        put("lat", lat)
        put("lng", lng)
        put("accuracy", accuracy.toDouble())
        put("speed", speed.toDouble())
        put("battery", battery)
        put("is_charging", isCharging)
        put("provider", provider)
        put("recorded_at", recordedAt)
    }
}

class OfflineQueueDb(context: Context) :
    SQLiteOpenHelper(context, "offline_gps_queue.db", null, 1) {

    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL(
            """
            CREATE TABLE pending_points (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                lat REAL NOT NULL,
                lng REAL NOT NULL,
                accuracy REAL NOT NULL,
                speed REAL NOT NULL,
                battery INTEGER NOT NULL,
                is_charging INTEGER NOT NULL,
                provider TEXT NOT NULL,
                recorded_at INTEGER NOT NULL
            )
            """.trimIndent()
        )
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) = Unit

    @Synchronized
    fun enqueue(
        lat: Double,
        lng: Double,
        accuracy: Float,
        speed: Float,
        battery: Int,
        isCharging: Boolean,
        provider: String,
        recordedAt: Long
    ) {
        val cv = ContentValues().apply {
            put("lat", lat)
            put("lng", lng)
            put("accuracy", accuracy)
            put("speed", speed)
            put("battery", battery)
            put("is_charging", if (isCharging) 1 else 0)
            put("provider", provider)
            put("recorded_at", recordedAt)
        }
        writableDatabase.insert("pending_points", null, cv)
        // 防止长期断网无限膨胀，最多保留最近 2000 条
        writableDatabase.execSQL(
            "DELETE FROM pending_points WHERE id NOT IN (SELECT id FROM pending_points ORDER BY id DESC LIMIT 2000)"
        )
    }

    @Synchronized
    fun peekBatch(limit: Int = 50): List<QueuedPoint> {
        val list = mutableListOf<QueuedPoint>()
        readableDatabase.rawQuery(
            "SELECT id, lat, lng, accuracy, speed, battery, is_charging, provider, recorded_at FROM pending_points ORDER BY id ASC LIMIT ?",
            arrayOf(limit.toString())
        ).use { c ->
            while (c.moveToNext()) {
                list.add(
                    QueuedPoint(
                        id = c.getLong(0),
                        lat = c.getDouble(1),
                        lng = c.getDouble(2),
                        accuracy = c.getFloat(3),
                        speed = c.getFloat(4),
                        battery = c.getInt(5),
                        isCharging = c.getInt(6) != 0,
                        provider = c.getString(7),
                        recordedAt = c.getLong(8)
                    )
                )
            }
        }
        return list
    }

    @Synchronized
    fun deleteUpTo(maxId: Long) {
        writableDatabase.delete("pending_points", "id <= ?", arrayOf(maxId.toString()))
    }
}
