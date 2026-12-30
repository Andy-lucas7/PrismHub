package com.prismhub.app.stream

import android.graphics.SurfaceTexture
import android.opengl.EGL14
import android.opengl.EGLConfig
import android.opengl.EGLContext
import android.opengl.EGLDisplay
import android.opengl.EGLExt
import android.opengl.EGLSurface
import android.opengl.GLES11Ext
import android.opengl.GLES20
import android.os.Handler
import android.os.HandlerThread
import android.os.Process
import android.util.Log
import android.view.Surface
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit

/** The picture's colour on this phone, in percent; 100 leaves it as the PC sent it. */
internal data class ColorGrade(val saturation: Int = 100, val contrast: Int = 100, val gamma: Int = 100) {
    val neutral get() = this == NONE

    companion object {
        val NONE = ColorGrade()
    }
}

/**
 * One GPU pass between the decoder and the screen: the decoder draws into [input], and each frame goes to
 * [output] with the colour adjusted. It only exists while there is something to adjust; otherwise the
 * decoder writes straight to the screen and this costs nothing.
 */
internal class ColorPass private constructor(
    private val output: Surface,
    private var grade: ColorGrade,
    private val onDrawn: (atNs: Long) -> Unit
) {
    private val thread = HandlerThread("stream-color", Process.THREAD_PRIORITY_URGENT_DISPLAY).apply { start() }
    private val handler = Handler(thread.looper)

    private var display: EGLDisplay = EGL14.EGL_NO_DISPLAY
    private var context: EGLContext = EGL14.EGL_NO_CONTEXT
    private var window: EGLSurface = EGL14.EGL_NO_SURFACE
    private var texture: SurfaceTexture? = null
    private var source: Surface? = null
    private var name = 0
    private var program = 0
    private var uTransform = 0
    private var uSaturation = 0
    private var uContrast = 0
    private var uGamma = 0
    private val transform = FloatArray(16)
    private val size = IntArray(1)
    private var hasFrame = false

    /** Where the decoder draws. */
    val input: Surface get() = source!!

    fun set(next: ColorGrade) {
        handler.post {
            if (next == grade) return@post
            grade = next
            // A still picture on the PC sends nothing new: the last frame is drawn again.
            if (hasFrame) draw(null)
        }
    }

    /** The screen's surface changed: a still picture would otherwise stay as the old buffer had it. */
    fun redraw() {
        handler.post { if (hasFrame) draw(null) }
    }

    /** Returns only after the screen's surface is free for someone else. */
    fun close() {
        handler.post(::destroy)
        thread.quitSafely()
        runCatching { thread.join(1000) }
    }

    private fun create() {
        display = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY)
        check(EGL14.eglInitialize(display, IntArray(2), 0, IntArray(2), 1)) { "eglInitialize" }
        val configs = arrayOfNulls<EGLConfig>(1)
        val want = intArrayOf(
            EGL14.EGL_RED_SIZE, 8, EGL14.EGL_GREEN_SIZE, 8, EGL14.EGL_BLUE_SIZE, 8,
            EGL14.EGL_RENDERABLE_TYPE, EGL14.EGL_OPENGL_ES2_BIT, EGL14.EGL_NONE
        )
        check(EGL14.eglChooseConfig(display, want, 0, configs, 0, 1, IntArray(1), 0) && configs[0] != null) { "eglChooseConfig" }
        context = EGL14.eglCreateContext(
            display, configs[0], EGL14.EGL_NO_CONTEXT, intArrayOf(EGL14.EGL_CONTEXT_CLIENT_VERSION, 2, EGL14.EGL_NONE), 0
        )
        check(context != EGL14.EGL_NO_CONTEXT) { "eglCreateContext" }
        window = EGL14.eglCreateWindowSurface(display, configs[0], output, intArrayOf(EGL14.EGL_NONE), 0)
        check(window != EGL14.EGL_NO_SURFACE) { "eglCreateWindowSurface ${EGL14.eglGetError()}" }
        check(EGL14.eglMakeCurrent(display, window, window, context)) { "eglMakeCurrent" }
        // Never wait for the screen: the newest frame replaces the one still queued.
        EGL14.eglSwapInterval(display, 0)

        program = link()
        GLES20.glUseProgram(program)
        uTransform = GLES20.glGetUniformLocation(program, "uTransform")
        uSaturation = GLES20.glGetUniformLocation(program, "uSaturation")
        uContrast = GLES20.glGetUniformLocation(program, "uContrast")
        uGamma = GLES20.glGetUniformLocation(program, "uGamma")
        val quad = ByteBuffer.allocateDirect(32).order(ByteOrder.nativeOrder()).asFloatBuffer()
            .apply { put(floatArrayOf(-1f, -1f, 1f, -1f, -1f, 1f, 1f, 1f)).position(0) }
        val at = GLES20.glGetAttribLocation(program, "aPosition")
        val names = IntArray(1)
        // The corners live on the GPU. Pointing it at [quad] itself keeps only an address: once the garbage
        // collector takes the memory back, every frame is drawn from rubbish and nothing reaches the screen.
        GLES20.glGenBuffers(1, names, 0)
        GLES20.glBindBuffer(GLES20.GL_ARRAY_BUFFER, names[0])
        GLES20.glBufferData(GLES20.GL_ARRAY_BUFFER, 32, quad, GLES20.GL_STATIC_DRAW)
        GLES20.glVertexAttribPointer(at, 2, GLES20.GL_FLOAT, false, 0, 0)
        GLES20.glEnableVertexAttribArray(at)

        GLES20.glGenTextures(1, names, 0)
        name = names[0]
        val target = GLES11Ext.GL_TEXTURE_EXTERNAL_OES
        GLES20.glBindTexture(target, name)
        GLES20.glTexParameteri(target, GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_LINEAR)
        GLES20.glTexParameteri(target, GLES20.GL_TEXTURE_MAG_FILTER, GLES20.GL_LINEAR)
        GLES20.glTexParameteri(target, GLES20.GL_TEXTURE_WRAP_S, GLES20.GL_CLAMP_TO_EDGE)
        GLES20.glTexParameteri(target, GLES20.GL_TEXTURE_WRAP_T, GLES20.GL_CLAMP_TO_EDGE)
        texture = SurfaceTexture(name).also { t ->
            t.setOnFrameAvailableListener({ draw(it) }, handler)
            source = Surface(t)
        }
    }

    /** [fresh]: the texture with a new frame waiting; null draws the last one again. */
    private fun draw(fresh: SurfaceTexture?) {
        val t = texture ?: return
        runCatching {
            if (fresh != null) {
                fresh.updateTexImage()
                fresh.getTransformMatrix(transform)
                hasFrame = true
            }
            // The screen's buffers take turns: one presented without being drawn shows an old picture again,
            // and a few of them loop. So it is cleared first and only presented when the drawing worked.
            while (GLES20.glGetError() != GLES20.GL_NO_ERROR) Unit
            GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT)
            // Asked only now: clearing takes the next buffer, and right after a resize the one before it still had
            // the old size, which would leave the picture cut.
            EGL14.eglQuerySurface(display, window, EGL14.EGL_WIDTH, size, 0)
            val w = size[0]
            EGL14.eglQuerySurface(display, window, EGL14.EGL_HEIGHT, size, 0)
            GLES20.glViewport(0, 0, w, size[0])
            GLES20.glUniformMatrix4fv(uTransform, 1, false, transform, 0)
            GLES20.glUniform1f(uSaturation, grade.saturation / 100f)
            GLES20.glUniform1f(uContrast, grade.contrast / 100f)
            GLES20.glUniform1f(uGamma, grade.gamma / 100f)
            GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4)
            val error = GLES20.glGetError()
            check(error == GLES20.GL_NO_ERROR) { "draw: GL error $error" }
            val at = System.nanoTime()
            if (fresh != null) EGLExt.eglPresentationTimeANDROID(display, window, t.timestamp.takeIf { it > 0 } ?: at)
            else EGLExt.eglPresentationTimeANDROID(display, window, at)
            check(EGL14.eglSwapBuffers(display, window)) { "eglSwapBuffers ${EGL14.eglGetError()}" }
            if (fresh != null) onDrawn(at)
        }.onFailure { Log.w(TAG, "colour pass", it) }
    }

    private fun link(): Int {
        fun shader(type: Int, code: String) = GLES20.glCreateShader(type).also { s ->
            GLES20.glShaderSource(s, code)
            GLES20.glCompileShader(s)
            val ok = IntArray(1)
            GLES20.glGetShaderiv(s, GLES20.GL_COMPILE_STATUS, ok, 0)
            check(ok[0] != 0) { GLES20.glGetShaderInfoLog(s) }
        }
        val p = GLES20.glCreateProgram()
        GLES20.glAttachShader(p, shader(GLES20.GL_VERTEX_SHADER, VERTEX))
        GLES20.glAttachShader(p, shader(GLES20.GL_FRAGMENT_SHADER, FRAGMENT))
        GLES20.glLinkProgram(p)
        val ok = IntArray(1)
        GLES20.glGetProgramiv(p, GLES20.GL_LINK_STATUS, ok, 0)
        check(ok[0] != 0) { GLES20.glGetProgramInfoLog(p) }
        return p
    }

    private fun destroy() {
        source?.release()
        source = null
        texture?.release()
        texture = null
        if (display == EGL14.EGL_NO_DISPLAY) return
        EGL14.eglMakeCurrent(display, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT)
        if (window != EGL14.EGL_NO_SURFACE) EGL14.eglDestroySurface(display, window)
        // The context takes its program, texture and corners with it.
        if (context != EGL14.EGL_NO_CONTEXT) EGL14.eglDestroyContext(display, context)
        EGL14.eglReleaseThread()
        display = EGL14.EGL_NO_DISPLAY
    }

    companion object {
        private const val TAG = "PrismStream"

        /** Null when this phone's GPU refuses: the picture then goes straight to the screen, unadjusted. */
        fun open(output: Surface, grade: ColorGrade, onDrawn: (atNs: Long) -> Unit): ColorPass? {
            val pass = ColorPass(output, grade, onDrawn)
            val done = CountDownLatch(1)
            var ok = false
            pass.handler.post {
                ok = runCatching { pass.create() }.onFailure { Log.w(TAG, "colour pass", it) }.isSuccess
                done.countDown()
            }
            if (done.await(1, TimeUnit.SECONDS) && ok) return pass
            pass.close()
            return null
        }

        private const val VERTEX = """
            attribute vec4 aPosition;
            uniform mat4 uTransform;
            varying vec2 vAt;
            void main() {
                gl_Position = aPosition;
                vAt = (uTransform * vec4(aPosition.xy * 0.5 + 0.5, 0.0, 1.0)).xy;
            }
        """

        // Gamma as on a monitor (above 1 darkens the middle tones), then contrast around grey, then saturation.
        private const val FRAGMENT = """#extension GL_OES_EGL_image_external : require
            #ifdef GL_FRAGMENT_PRECISION_HIGH
            precision highp float;
            #else
            precision mediump float;
            #endif
            uniform samplerExternalOES uFrame;
            uniform float uSaturation;
            uniform float uContrast;
            uniform float uGamma;
            varying vec2 vAt;
            void main() {
                vec3 c = pow(clamp(texture2D(uFrame, vAt).rgb, 0.0, 1.0), vec3(uGamma));
                c = (c - 0.5) * uContrast + 0.5;
                float grey = dot(c, vec3(0.2126, 0.7152, 0.0722));
                gl_FragColor = vec4(clamp(mix(vec3(grey), c, uSaturation), 0.0, 1.0), 1.0);
            }
        """
    }
}
