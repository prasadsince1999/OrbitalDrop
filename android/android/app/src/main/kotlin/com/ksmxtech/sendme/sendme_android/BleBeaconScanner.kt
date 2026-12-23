package com.ksmxtech.sendme.sendme_android

import android.Manifest
import android.annotation.SuppressLint
import android.bluetooth.BluetoothManager
import android.bluetooth.le.ScanCallback
import android.bluetooth.le.ScanFilter
import android.bluetooth.le.ScanResult
import android.bluetooth.le.ScanSettings
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import androidx.core.content.ContextCompat

/**
 * Bounded burst scanner for OrbitalDrop's 16-byte BLE discovery beacons.
 *
 * Security invariant: beacons contain only `(IPv4, port, ephemeral nonce, flags)` protected
 * by CRC-16/CCITT — never a PIN or bearer token. Flutter verifies every beacon via direct
 * Wi-Fi TCP `GET /api/health` before surfacing or pairing with the host.
 */
object BleBeaconScanner {
    const val COMPANY_ID: Int = 0xFFFF
    const val MAGIC_0: Byte = 0x4F // 'O'
    const val MAGIC_1: Byte = 0x44 // 'D'
    const val VERSION: Byte = 0x01
    const val PAYLOAD_LEN: Int = 16
    const val FLAG_HOTSPOT_ACTIVE: Int = 1 shl 1
    const val LOCAL_NETWORK_PERM: String = "android.permission.ACCESS_LOCAL_NETWORK"

    data class BeaconHit(
        val ip: String,
        val port: Int,
        val nonceHex: String,
        val flags: Int,
        val rssi: Int,
    ) {
        fun toMap(): Map<String, Any> = hashMapOf(
            "ip" to ip,
            "port" to port,
            "nonce" to nonceHex,
            "flags" to flags,
            "rssi" to rssi,
            "hotspot" to ((flags and FLAG_HOTSPOT_ACTIVE) != 0),
        )
    }

    /** BLE scan permissions only — kept separate from ACCESS_LOCAL_NETWORK so neither masks the other. */
    fun requiredPermissions(): Array<String> =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            arrayOf(Manifest.permission.BLUETOOTH_SCAN)
        } else {
            arrayOf(Manifest.permission.ACCESS_FINE_LOCATION)
        }

    fun hasLocalNetworkPermission(context: Context): Boolean =
        if (Build.VERSION.SDK_INT >= 37) {
            ContextCompat.checkSelfPermission(context, LOCAL_NETWORK_PERM) == PackageManager.PERMISSION_GRANTED
        } else {
            true
        }

    fun hasBleOnlyPermission(context: Context): Boolean {
        val perm = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            Manifest.permission.BLUETOOTH_SCAN
        } else {
            Manifest.permission.ACCESS_FINE_LOCATION
        }
        return ContextCompat.checkSelfPermission(context, perm) == PackageManager.PERMISSION_GRANTED
    }

    fun hasScanPermission(context: Context): Boolean = hasBleOnlyPermission(context)

    fun crc16Ccitt(bytes: ByteArray, length: Int = bytes.size): Int {
        var crc = 0xFFFF
        for (i in 0 until length) {
            crc = crc xor ((bytes[i].toInt() and 0xFF) shl 8)
            for (b in 0 until 8) {
                crc = if ((crc and 0x8000) != 0) {
                    ((crc shl 1) xor 0x1021) and 0xFFFF
                } else {
                    (crc shl 1) and 0xFFFF
                }
            }
        }
        return crc and 0xFFFF
    }

    fun parsePayload(data: ByteArray, rssi: Int): BeaconHit? {
        if (data.size != PAYLOAD_LEN) return null
        if (data[0] != MAGIC_0 || data[1] != MAGIC_1 || data[2] != VERSION) return null
        val expected = crc16Ccitt(data, 14)
        val actual = ((data[14].toInt() and 0xFF) shl 8) or (data[15].toInt() and 0xFF)
        if (expected != actual) return null
        val ip = "${data[4].toInt() and 0xFF}.${data[5].toInt() and 0xFF}.${data[6].toInt() and 0xFF}.${data[7].toInt() and 0xFF}"
        val port = ((data[8].toInt() and 0xFF) shl 8) or (data[9].toInt() and 0xFF)
        if (port <= 0 || port > 65535) return null
        val nonce = ((data[10].toInt() and 0xFF) shl 24) or
            ((data[11].toInt() and 0xFF) shl 16) or
            ((data[12].toInt() and 0xFF) shl 8) or
            (data[13].toInt() and 0xFF)
        val nonceHex = String.format("%08x", nonce)
        return BeaconHit(
            ip = ip,
            port = port,
            nonceHex = nonceHex,
            flags = data[3].toInt() and 0xFF,
            rssi = rssi,
        )
    }

    @SuppressLint("MissingPermission")
    fun scanBurst(
        context: Context,
        timeoutMs: Long = 2600L,
        onComplete: (List<Map<String, Any>>) -> Unit,
    ) {
        if (!hasScanPermission(context)) {
            onComplete(emptyList())
            return
        }
        val btManager = context.getSystemService(Context.BLUETOOTH_SERVICE) as? BluetoothManager
        val adapter = btManager?.adapter
        if (adapter == null || !adapter.isEnabled) {
            onComplete(emptyList())
            return
        }
        val scanner = adapter.bluetoothLeScanner
        if (scanner == null) {
            onComplete(emptyList())
            return
        }

        val handler = Handler(Looper.getMainLooper())
        val hits = LinkedHashMap<String, BeaconHit>()
        var finished = false

        val callback = object : ScanCallback() {
            override fun onScanResult(callbackType: Int, result: ScanResult?) {
                val record = result?.scanRecord ?: return
                val mfr = record.getManufacturerSpecificData(COMPANY_ID) ?: return
                val hit = parsePayload(mfr, result.rssi) ?: return
                val key = "${hit.ip}:${hit.port}"
                val prev = hits[key]
                if (prev == null || hit.rssi > prev.rssi) {
                    hits[key] = hit
                }
            }

            override fun onScanFailed(errorCode: Int) {
                if (!finished) {
                    finished = true
                    handler.removeCallbacksAndMessages(null)
                    onComplete(emptyList())
                }
            }
        }

        val finishRunnable = Runnable {
            if (!finished) {
                finished = true
                runCatching { scanner.stopScan(callback) }
                val ordered = hits.values
                    .sortedByDescending { it.rssi }
                    .map { it.toMap() }
                onComplete(ordered)
            }
        }

        val filter = ScanFilter.Builder()
            .setManufacturerData(
                COMPANY_ID,
                byteArrayOf(MAGIC_0, MAGIC_1, VERSION),
                byteArrayOf(0xFF.toByte(), 0xFF.toByte(), 0xFF.toByte()),
            )
            .build()

        val settings = ScanSettings.Builder()
            .setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY)
            .build()

        val started = runCatching {
            scanner.startScan(listOf(filter), settings, callback)
            true
        }.getOrDefault(false)

        if (!started) {
            onComplete(emptyList())
            return
        }
        handler.postDelayed(finishRunnable, timeoutMs)
    }
}
