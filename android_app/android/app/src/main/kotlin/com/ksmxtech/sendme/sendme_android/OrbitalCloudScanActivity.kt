package com.ksmxtech.sendme.sendme_android

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.SurfaceTexture
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.os.Bundle
import android.util.Size
import android.util.TypedValue
import android.view.Gravity
import android.view.Surface
import android.view.TextureView
import android.view.View
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.LifecycleRegistry
import java.util.concurrent.Executors
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin

/**
 * Native CameraX optical decoder for OrbitalDrop's Apple-style spherical Particle Cloud pairing orb.
 *
 * Uses `androidx.camera:camera-camera2` and `camera-lifecycle` already bundled by `mobile_scanner`.
 * Aligns the circular glowing orb inside the viewfinder reticle, reads both 32-star polar rings,
 * verifies CRC-12 across 2 matching frames, and returns `ip` + `pin` to Flutter.
 */
class OrbitalCloudScanActivity : Activity(), LifecycleOwner {
    companion object {
        const val EXTRA_IP = "ip"
        const val EXTRA_PIN = "pin"
        private const val REQ_CAM = 4201
        private const val RING_A_FRAC = 0.49f
        private const val RING_B_FRAC = 0.67f
        private const val HALO_RING_FRAC = 0.85f
    }

    private lateinit var lifecycleRegistry: LifecycleRegistry
    override val lifecycle: Lifecycle
        get() = lifecycleRegistry

    private lateinit var textureView: TextureView
    private lateinit var statusView: TextView
    private val analysisExecutor = Executors.newSingleThreadExecutor()
    private var cameraProvider: ProcessCameraProvider? = null
    private var lastCandidate: Pair<String, String>? = null
    private var finished = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        lifecycleRegistry = LifecycleRegistry(this)
        lifecycleRegistry.currentState = Lifecycle.State.CREATED

        val density = resources.displayMetrics.density
        fun dp(v: Float): Int = (v * density).roundToInt()

        val root = FrameLayout(this).apply {
            setBackgroundColor(Color.parseColor("#07090E"))
        }

        textureView = TextureView(this)
        root.addView(
            textureView,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
            ),
        )

        root.addView(
            OrbitalCloudReticleView(this),
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT,
            ),
        )

        // Top Aerospace HUD Bar (Back button + Title + Live SEARCHING pill)
        val topBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(14f), dp(10f), dp(14f), dp(10f))
            background = GradientDrawable().apply {
                setColor(Color.parseColor("#CC070B12"))
                cornerRadius = dp(14f).toFloat()
                setStroke(dp(1f), Color.parseColor("#4438BDF8"))
            }
        }
        val backBtn = TextView(this).apply {
            text = "‹"
            setTextColor(Color.parseColor("#38BDF8"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 22f)
            typeface = Typeface.MONOSPACE
            gravity = Gravity.CENTER
            includeFontPadding = false
            background = GradientDrawable().apply {
                setColor(Color.parseColor("#FF0F172A"))
                cornerRadius = dp(9f).toFloat()
                setStroke(dp(1f), Color.parseColor("#5538BDF8"))
            }
            setOnClickListener { finish() }
        }
        topBar.addView(backBtn, LinearLayout.LayoutParams(dp(36f), dp(36f)))

        val titleCol = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(dp(12f), 0, dp(8f), 0)
        }
        titleCol.addView(TextView(this).apply {
            text = "OPTICAL LOCK • BEACON"
            setTextColor(Color.parseColor("#38BDF8"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 8.5f)
            typeface = Typeface.create(Typeface.MONOSPACE, Typeface.BOLD)
            letterSpacing = 0.08f
        })
        titleCol.addView(TextView(this).apply {
            text = "ORBITAL CLOUD"
            setTextColor(Color.parseColor("#F4F6FA"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
            typeface = Typeface.create(Typeface.MONOSPACE, Typeface.BOLD)
            letterSpacing = 0.05f
        })
        topBar.addView(titleCol, LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f))

        val statusPill = TextView(this).apply {
            text = "● SEEKING"
            setTextColor(Color.parseColor("#38BDF8"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 8.5f)
            typeface = Typeface.create(Typeface.MONOSPACE, Typeface.BOLD)
            setPadding(dp(9f), dp(5f), dp(9f), dp(5f))
            background = GradientDrawable().apply {
                setColor(Color.parseColor("#2438BDF8"))
                cornerRadius = dp(6f).toFloat()
                setStroke(dp(1f), Color.parseColor("#7738BDF8"))
            }
        }
        topBar.addView(statusPill, LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT, LinearLayout.LayoutParams.WRAP_CONTENT))

        val topLp = FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT,
            FrameLayout.LayoutParams.WRAP_CONTENT,
            Gravity.TOP,
        ).apply {
            leftMargin = dp(14f)
            rightMargin = dp(14f)
            topMargin = dp(42f)
        }
        root.addView(topBar, topLp)

        // Bottom Aerospace Dock Card (Vertical layout — ZERO overlap guaranteed!)
        val bottomCard = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            setPadding(dp(16f), dp(14f), dp(16f), dp(14f))
            background = GradientDrawable().apply {
                setColor(Color.parseColor("#EE0B111C"))
                cornerRadius = dp(18f).toFloat()
                setStroke(dp(1f), Color.parseColor("#5538BDF8"))
            }
        }

        statusView = TextView(this).apply {
            text = "ALIGN BEACON IN RETICLE"
            setTextColor(Color.parseColor("#F4F6FA"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
            typeface = Typeface.create(Typeface.MONOSPACE, Typeface.BOLD)
            letterSpacing = 0.06f
            gravity = Gravity.CENTER
        }
        bottomCard.addView(
            statusView,
            LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ),
        )

        val hintView = TextView(this).apply {
            text = "Hold 15–25 cm from Windows • Polaris dot at top"
            setTextColor(Color.parseColor("#94A3B8"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 9.6f)
            typeface = Typeface.MONOSPACE
            gravity = Gravity.CENTER
        }
        bottomCard.addView(
            hintView,
            LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT,
            ).apply { topMargin = dp(5f) },
        )

        val switchQr = TextView(this).apply {
            text = "SCAN CLASSIC QR INSTEAD"
            setTextColor(Color.parseColor("#38BDF8"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 10.5f)
            typeface = Typeface.create(Typeface.MONOSPACE, Typeface.BOLD)
            letterSpacing = 0.06f
            gravity = Gravity.CENTER
            isClickable = true
            isFocusable = true
            background = GradientDrawable().apply {
                setColor(Color.parseColor("#FF141C2B"))
                cornerRadius = dp(11f).toFloat()
                setStroke(dp(1f), Color.parseColor("#8838BDF8"))
            }
            setOnClickListener {
                setResult(RESULT_FIRST_USER)
                finish()
            }
        }
        bottomCard.addView(
            switchQr,
            LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                dp(44f),
            ).apply { topMargin = dp(12f) },
        )

        val bottomLp = FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT,
            FrameLayout.LayoutParams.WRAP_CONTENT,
            Gravity.BOTTOM,
        ).apply {
            leftMargin = dp(14f)
            rightMargin = dp(14f)
            bottomMargin = dp(24f)
        }
        root.addView(bottomCard, bottomLp)

        ViewCompat.setOnApplyWindowInsetsListener(root) { _, insets ->
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars())
            topLp.topMargin = bars.top + dp(10f)
            topBar.layoutParams = topLp
            bottomLp.bottomMargin = bars.bottom + dp(14f)
            bottomCard.layoutParams = bottomLp
            insets
        }

        setContentView(root)

        if (ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA)
            == PackageManager.PERMISSION_GRANTED
        ) {
            startCameraWhenReady()
        } else {
            ActivityCompat.requestPermissions(this, arrayOf(Manifest.permission.CAMERA), REQ_CAM)
        }
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == REQ_CAM && grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED) {
            startCameraWhenReady()
        } else {
            statusView.text = "Camera permission required — tap Classic QR or enter PIN"
        }
    }

    private fun startCameraWhenReady() {
        if (textureView.isAvailable) {
            bindCamera()
        } else {
            textureView.surfaceTextureListener = object : TextureView.SurfaceTextureListener {
                override fun onSurfaceTextureAvailable(st: SurfaceTexture, w: Int, h: Int) {
                    bindCamera()
                }
                override fun onSurfaceTextureSizeChanged(st: SurfaceTexture, w: Int, h: Int) {}
                override fun onSurfaceTextureDestroyed(st: SurfaceTexture): Boolean = true
                override fun onSurfaceTextureUpdated(st: SurfaceTexture) {}
            }
        }
    }

    private fun bindCamera() {
        val future = ProcessCameraProvider.getInstance(this)
        future.addListener({
            try {
                val provider = future.get()
                cameraProvider = provider
                val preview = Preview.Builder().build()
                preview.setSurfaceProvider { request ->
                    val st = textureView.surfaceTexture
                    if (st == null) {
                        request.willNotProvideSurface()
                        return@setSurfaceProvider
                    }
                    st.setDefaultBufferSize(request.resolution.width, request.resolution.height)
                    // Apply centerCrop matrix so tall 20:9 displays never stretch the circular orb preview
                    val viewW = textureView.width.toFloat()
                    val viewH = textureView.height.toFloat()
                    if (viewW > 0f && viewH > 0f) {
                        val bufW = request.resolution.height.toFloat()
                        val bufH = request.resolution.width.toFloat()
                        val scale = maxOf(viewW / bufW, viewH / bufH)
                        val sx = (bufW * scale) / viewW
                        val sy = (bufH * scale) / viewH
                        val matrix = Matrix().apply {
                            setScale(sx, sy, viewW * 0.5f, viewH * 0.5f)
                        }
                        textureView.setTransform(matrix)
                    }
                    val surface = Surface(st)
                    request.provideSurface(surface, ContextCompat.getMainExecutor(this)) {
                        surface.release()
                    }
                }

                @Suppress("DEPRECATION")
                val analysis = ImageAnalysis.Builder()
                    .setTargetResolution(Size(640, 480))
                    .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                    .build()
                analysis.setAnalyzer(analysisExecutor) { image ->
                    processFrame(image)
                }

                provider.unbindAll()
                provider.bindToLifecycle(this, CameraSelector.DEFAULT_BACK_CAMERA, preview, analysis)
            } catch (e: Exception) {
                statusView.text = "Camera unavailable: ${e.message}"
            }
        }, ContextCompat.getMainExecutor(this))
    }

    private fun processFrame(image: ImageProxy) {
        if (finished) {
            image.close()
            return
        }
        try {
            val plane = image.planes[0]
            val buf = plane.buffer
            val rowStride = plane.rowStride
            val pixelStride = plane.pixelStride
            val w = image.width
            val h = image.height
            val cx = w * 0.5f
            val cy = h * 0.5f
            val minSide = minOf(w, h).toFloat()
            val rotDeg = image.imageInfo.rotationDegrees

            fun lumaAt(fx: Float, fy: Float): Float {
                val ix = fx.roundToInt().coerceIn(0, w - 1)
                val iy = fy.roundToInt().coerceIn(0, h - 1)
                val pos = iy * rowStride + ix * pixelStride
                if (pos < 0 || pos >= buf.limit()) return 0f
                return (buf.get(pos).toInt() and 0xFF).toFloat()
            }

            fun sampleDot(sx: Float, sy: Float, r: Float): Float {
                var sum = 0f
                var cnt = 0
                val ir = r.roundToInt().coerceAtLeast(1)
                for (dy in -ir..ir) {
                    for (dx in -ir..ir) {
                        if (dx * dx + dy * dy <= ir * ir) {
                            sum += lumaAt(sx + dx, sy + dy)
                            cnt++
                        }
                    }
                }
                return if (cnt > 0) sum / cnt else 0f
            }

            // Search tight concentric scales around the centered circular reticle (tolerates handheld distance!)
            val rotRad = Math.toRadians(rotDeg.toDouble()).toFloat()
            val scales = floatArrayOf(0.28f, 0.30f, 0.32f, 0.34f, 0.36f, 0.38f, 0.40f)
            for (sf in scales) {
                val orbR = minSide * sf
                val vals = FloatArray(64)
                var minV = Float.POSITIVE_INFINITY
                var maxV = Float.NEGATIVE_INFINITY
                for (i in 0 until 64) {
                    val ringR = orbR * if (i < 32) RING_A_FRAC else RING_B_FRAC
                    val slot = i % 32
                    // Rotate sampling angle to match sensor orientation so portrait holding works natively!
                    val ang = (-PI * 0.5 + (slot + 0.5) * (2.0 * PI / 32.0)).toFloat() - rotRad
                    val bx = cx + cos(ang) * ringR
                    val by = cy + sin(ang) * ringR
                    val v = sampleDot(bx, by, orbR * 0.022f)
                    vals[i] = v
                    if (v < minV) minV = v
                    if (v > maxV) maxV = v
                }
                if (maxV - minV < 38f) continue
                val thresh = (minV + maxV) * 0.5f
                var bits = 0UL
                for (i in 0 until 64) {
                    if (vals[i] >= thresh) {
                        bits = bits or (1UL shl (63 - i))
                    }
                }
                val decoded = unpackCloudBits(bits) ?: continue
                if (decoded == lastCandidate) {
                    finished = true
                    runOnUiThread {
                        val out = Intent().apply {
                            putExtra(EXTRA_IP, decoded.first)
                            putExtra(EXTRA_PIN, decoded.second)
                        }
                        setResult(RESULT_OK, out)
                        finish()
                    }
                    return
                } else {
                    lastCandidate = decoded
                }
            }
        } catch (_: Exception) {
        } finally {
            image.close()
        }
    }

    private fun crc12(payload52: ULong): Int {
        var crc = 0x0FFF
        for (i in 51 downTo 0) {
            val bit = ((payload52 shr i) and 1UL).toInt()
            val top = (crc shr 11) and 1
            crc = (crc shl 1) and 0x0FFF
            if ((top xor bit) != 0) crc = crc xor 0x080F
        }
        return crc and 0x0FFF
    }

    private fun unpackCloudBits(bits: ULong): Pair<String, String>? {
        val payload52 = bits shr 12
        val check = (bits and 0x0FFFUL).toInt()
        if (crc12(payload52) != check) return null
        val ipU32 = (payload52 shr 20).toInt()
        val pinU32 = (payload52 and 0x000FFFFFUL).toInt()
        val o0 = (ipU32 ushr 24) and 0xFF
        val o1 = (ipU32 ushr 16) and 0xFF
        val o2 = (ipU32 ushr 8) and 0xFF
        val o3 = ipU32 and 0xFF
        if (o0 == 0 || pinU32 > 999_999) return null
        return Pair("$o0.$o1.$o2.$o3", String.format("%06d", pinU32))
    }

    override fun onStart() {
        super.onStart()
        lifecycleRegistry.currentState = Lifecycle.State.STARTED
    }

    override fun onResume() {
        super.onResume()
        lifecycleRegistry.currentState = Lifecycle.State.RESUMED
    }

    override fun onPause() {
        lifecycleRegistry.currentState = Lifecycle.State.STARTED
        super.onPause()
    }

    override fun onDestroy() {
        lifecycleRegistry.currentState = Lifecycle.State.DESTROYED
        cameraProvider?.unbindAll()
        analysisExecutor.shutdown()
        super.onDestroy()
    }

    private class OrbitalCloudReticleView(ctx: Context) : View(ctx) {
        private val scrimPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.FILL
            color = Color.parseColor("#9E050810")
        }
        private val ringPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 4.5f
            color = Color.parseColor("#E038BDF8")
        }
        private val bracketPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 4.5f
            strokeCap = Paint.Cap.ROUND
            color = Color.parseColor("#FF5A1F")
        }
        private val subtlePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 2f
            color = Color.parseColor("#6638BDF8")
        }
        private val northGlowPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.FILL
            color = Color.parseColor("#6638BDF8")
        }
        private val northPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.FILL
            color = Color.WHITE
        }
        private val cutoutPath = Path().apply {
            fillType = Path.FillType.EVEN_ODD
        }

        override fun onDraw(canvas: Canvas) {
            val cx = width * 0.5f
            val cy = height * 0.48f
            val orbR = minOf(width, height) * 0.34f
            val haloR = orbR * HALO_RING_FRAC

            // Dark translucent vignette outside the circular scanning aperture
            cutoutPath.reset()
            cutoutPath.addRect(0f, 0f, width.toFloat(), height.toFloat(), Path.Direction.CW)
            cutoutPath.addCircle(cx, cy, orbR * 1.03f, Path.Direction.CW)
            canvas.drawPath(cutoutPath, scrimPaint)

            // Outer boundary & calibrated halo ring matching Windows Orbital Cloud
            canvas.drawCircle(cx, cy, orbR, subtlePaint)
            canvas.drawCircle(cx, cy, haloR, ringPaint)

            // Subtle aerospace cardinal brackets framing the orb
            val br = orbR * 1.08f
            for (deg in floatArrayOf(45f, 135f, 225f, 315f)) {
                canvas.drawArc(
                    RectF(cx - br, cy - br, cx + br, cy + br),
                    deg - 10f,
                    20f,
                    false,
                    bracketPaint,
                )
            }

            // Polaris north indicator matching the 12 o'clock star on Windows Orbital Cloud
            canvas.drawCircle(cx, cy - haloR, 18f, northGlowPaint)
            canvas.drawCircle(cx, cy - haloR, 8.5f, northPaint)
        }
    }
}
