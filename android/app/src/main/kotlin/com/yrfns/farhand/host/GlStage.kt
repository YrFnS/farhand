/*
 * Parts of the OpenGL setup follow scrcpy's OpenGLRunner:
 * Copyright (C) 2018 Genymobile
 * Copyright (C) 2018-2026 Romain Vimont
 * Licensed under the Apache License, Version 2.0. See NOTICE.
 */
package com.yrfns.farhand.host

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
import android.view.Surface
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException

/**
 * Stands between the screen and the encoder and keeps the latest picture of
 * the screen. Fed directly, an encoder encodes pictures nobody is ready for,
 * and one that is told to drop them loses the last one before the screen goes
 * still. Here a picture is encoded when it is asked for, any number of times.
 */
internal class GlStage(encoder: Surface, private val size: Size) : AutoCloseable {
    private val thread = HandlerThread("farhand-gl").apply { start() }
    private val handler = Handler(thread.looper)
    private var display: EGLDisplay = EGL14.EGL_NO_DISPLAY
    private var context: EGLContext = EGL14.EGL_NO_CONTEXT
    private var target: EGLSurface = EGL14.EGL_NO_SURFACE
    private lateinit var texture: SurfaceTexture
    private val matrix = FloatArray(16)
    private var program = 0
    private var closed = false

    private val lock = Object()
    private var arrived = 0L
    private var arrivedNanos = 0L
    private var failure: Exception? = null

    /** Where the screen goes. */
    lateinit var input: Surface
        private set

    init {
        try {
            onThread { open(encoder) }
        } catch (e: Exception) {
            close()
            throw e
        }
    }

    /** How many pictures of the screen came so far, and when the last one did. */
    fun latest(): Pair<Long, Long> = synchronized(lock) {
        failure?.let { throw it }
        arrived to arrivedNanos
    }

    /** Waits until more than [seen] pictures came, but not longer than [nanos]. */
    fun await(seen: Long, nanos: Long) {
        val until = System.nanoTime() + nanos
        synchronized(lock) {
            while (arrived <= seen && failure == null) {
                val rest = until - System.nanoTime()
                if (rest <= 0) return
                lock.wait(rest / 1_000_000, (rest % 1_000_000).toInt())
            }
        }
    }

    /** Gives the latest picture to the encoder. Returns before that is done. */
    fun draw(timeNanos: Long) {
        handler.post { orFail { render(timeNanos) } }
    }

    /** An exception on this thread would end the whole app. The next call hears of it instead. */
    private fun orFail(work: () -> Unit) {
        try {
            work()
        } catch (e: RuntimeException) {
            synchronized(lock) {
                failure = IllegalStateException(e.message, e)
                lock.notifyAll()
            }
        }
    }

    override fun close() {
        if (closed) return
        closed = true
        try {
            onThread { release() }
        } finally {
            // What waits in line is still done.
            thread.quitSafely()
        }
    }

    private fun onThread(work: () -> Unit) {
        val done = CompletableFuture<Unit>()
        val queued = handler.post {
            orFail(work)
            done.complete(Unit)
        }
        check(queued) { "the drawing thread is gone" }
        try {
            done.get(PATIENCE_SECONDS, TimeUnit.SECONDS)
        } catch (_: TimeoutException) {
            // An encoder that hangs holds this thread in `eglSwapBuffers`. It comes free when the
            // encoder is released, so whoever waits here must go on and do that.
            throw IllegalStateException("the graphics chip or the encoder hangs")
        }
        synchronized(lock) { failure }?.let { throw it }
    }

    private fun open(encoder: Surface) {
        display = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY)
        val version = IntArray(2)
        must(EGL14.eglInitialize(display, version, 0, version, 1), "start OpenGL")
        val configs = arrayOfNulls<EGLConfig>(1)
        val found = IntArray(1)
        EGL14.eglChooseConfig(display, CONFIG, 0, configs, 0, 1, found, 0)
        must(found[0] > 0, "find an OpenGL setup for video")
        val contextWish = intArrayOf(EGL14.EGL_CONTEXT_CLIENT_VERSION, 2, EGL14.EGL_NONE)
        context = EGL14.eglCreateContext(display, configs[0], EGL14.EGL_NO_CONTEXT, contextWish, 0)
        must(context != EGL14.EGL_NO_CONTEXT, "make an OpenGL context")
        target = EGL14.eglCreateWindowSurface(display, configs[0], encoder, intArrayOf(EGL14.EGL_NONE), 0)
        must(target != EGL14.EGL_NO_SURFACE, "draw to the encoder")
        must(EGL14.eglMakeCurrent(display, target, target, context), "use OpenGL")
        openProgram()
        openTexture()
    }

    private fun openTexture() {
        val names = IntArray(1)
        GLES20.glGenTextures(1, names, 0)
        val kind = GLES11Ext.GL_TEXTURE_EXTERNAL_OES
        GLES20.glBindTexture(kind, names[0])
        // The system scales to the exact size, so each point is read as it is.
        GLES20.glTexParameteri(kind, GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_LINEAR)
        GLES20.glTexParameteri(kind, GLES20.GL_TEXTURE_MAG_FILTER, GLES20.GL_LINEAR)
        GLES20.glTexParameteri(kind, GLES20.GL_TEXTURE_WRAP_S, GLES20.GL_CLAMP_TO_EDGE)
        GLES20.glTexParameteri(kind, GLES20.GL_TEXTURE_WRAP_T, GLES20.GL_CLAMP_TO_EDGE)
        checkGl("make a texture")
        texture = SurfaceTexture(names[0])
        texture.setDefaultBufferSize(size.width, size.height)
        // Taken at once and not when it is drawn: a full queue would make
        // the system drop the newest picture.
        texture.setOnFrameAvailableListener({ orFail(::take) }, handler)
        input = Surface(texture)
    }

    private fun take() {
        texture.updateTexImage()
        texture.getTransformMatrix(matrix)
        synchronized(lock) {
            arrived++
            arrivedNanos = System.nanoTime()
            lock.notifyAll()
        }
    }

    private fun openProgram() {
        program = GLES20.glCreateProgram()
        for ((kind, text) in listOf(GLES20.GL_VERTEX_SHADER to VERTEX, GLES20.GL_FRAGMENT_SHADER to FRAGMENT)) {
            val shader = GLES20.glCreateShader(kind)
            GLES20.glShaderSource(shader, text)
            GLES20.glCompileShader(shader)
            GLES20.glAttachShader(program, shader)
        }
        GLES20.glLinkProgram(program)
        val linked = IntArray(1)
        GLES20.glGetProgramiv(program, GLES20.GL_LINK_STATUS, linked, 0)
        must(linked[0] == GLES20.GL_TRUE, "build the shaders: ${GLES20.glGetProgramInfoLog(program)}")
        GLES20.glUseProgram(program)
        val corner = GLES20.glGetAttribLocation(program, "corner")
        GLES20.glEnableVertexAttribArray(corner)
        GLES20.glVertexAttribPointer(corner, 2, GLES20.GL_FLOAT, false, 0, CORNERS)
        checkGl("use the shaders")
    }

    private fun render(timeNanos: Long) {
        GLES20.glViewport(0, 0, size.width, size.height)
        GLES20.glUniformMatrix4fv(GLES20.glGetUniformLocation(program, "turn"), 1, false, matrix, 0)
        GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4)
        checkGl("draw the screen")
        EGLExt.eglPresentationTimeANDROID(display, target, timeNanos)
        must(EGL14.eglSwapBuffers(display, target), "hand a picture to the encoder")
    }

    private fun release() {
        synchronized(lock) { failure = null }
        if (::texture.isInitialized) {
            texture.setOnFrameAvailableListener(null)
            input.release()
            texture.release()
        }
        if (display == EGL14.EGL_NO_DISPLAY) return
        val none = EGL14.EGL_NO_SURFACE
        EGL14.eglMakeCurrent(display, none, none, EGL14.EGL_NO_CONTEXT)
        if (target != none) EGL14.eglDestroySurface(display, target)
        if (context != EGL14.EGL_NO_CONTEXT) EGL14.eglDestroyContext(display, context)
        EGL14.eglReleaseThread()
        // Not eglTerminate: the display is shared with the app's own windows.
        display = EGL14.EGL_NO_DISPLAY
    }

    private fun must(ok: Boolean, what: String) =
        check(ok) { "could not $what (0x%x)".format(EGL14.eglGetError()) }

    private fun checkGl(what: String) {
        val error = GLES20.glGetError()
        check(error == GLES20.GL_NO_ERROR) { "could not $what (0x%x)".format(error) }
    }

    private companion object {
        const val PATIENCE_SECONDS = 2L

        val CONFIG = intArrayOf(
            EGL14.EGL_RED_SIZE, 8,
            EGL14.EGL_GREEN_SIZE, 8,
            EGL14.EGL_BLUE_SIZE, 8,
            EGL14.EGL_RENDERABLE_TYPE, EGL14.EGL_OPENGL_ES2_BIT,
            EGLExt.EGL_RECORDABLE_ANDROID, 1,
            EGL14.EGL_NONE,
        )

        const val VERTEX = """
            attribute vec2 corner;
            uniform mat4 turn;
            varying vec2 place;
            void main() {
                gl_Position = vec4(corner * 2.0 - 1.0, 0.0, 1.0);
                place = (turn * vec4(corner, 0.0, 1.0)).xy;
            }
        """

        const val FRAGMENT = """
            #extension GL_OES_EGL_image_external : require
            precision mediump float;
            uniform samplerExternalOES screen;
            varying highp vec2 place;
            void main() { gl_FragColor = vec4(texture2D(screen, place).rgb, 1.0); }
        """

        /** The whole picture, as a strip of two triangles. */
        val CORNERS: java.nio.FloatBuffer = ByteBuffer.allocateDirect(8 * Float.SIZE_BYTES)
            .order(ByteOrder.nativeOrder()).asFloatBuffer()
            .put(floatArrayOf(0f, 0f, 1f, 0f, 0f, 1f, 1f, 1f)).also { it.rewind() }
    }
}
