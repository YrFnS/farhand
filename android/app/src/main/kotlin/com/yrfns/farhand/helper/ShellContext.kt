/*
 * Follows scrcpy's FakeContext and Workarounds:
 * Copyright (C) 2018 Genymobile
 * Copyright (C) 2018-2026 Romain Vimont
 * Licensed under the Apache License, Version 2.0. See NOTICE.
 * Changed: rewritten in Kotlin, and cut down to what Android 13 and newer need.
 */
package com.yrfns.farhand.helper

import android.app.Application
import android.app.Instrumentation
import android.content.AttributionSource
import android.content.Context
import android.content.ContextWrapper
import android.content.pm.ApplicationInfo
import android.os.Build
import android.os.Process

/**
 * A context for a program that is no app. Android's services want to know
 * which package is asking, and for ADB that is "com.android.shell".
 */
internal object ShellContext : ContextWrapper(Fake.systemContext()) {
    const val PACKAGE = "com.android.shell"

    override fun getPackageName(): String = PACKAGE
    override fun getOpPackageName(): String = PACKAGE
    override fun getApplicationContext(): Context = this
    override fun createPackageContext(packageName: String, flags: Int): Context = this
    override fun getDeviceId(): Int = 0

    override fun getAttributionSource(): AttributionSource =
        AttributionSource.Builder(Process.SHELL_UID).setPackageName(PACKAGE).build()

    override fun getSystemService(name: String): Any? {
        val service = super.getSystemService(name) ?: return null
        // These hand on the context they were made with, which would name another package. The last
        // is Samsung's own, which its clipboard asks for.
        if (name == Context.CLIPBOARD_SERVICE || name == Context.ACTIVITY_SERVICE || name == "semclipboard") {
            try {
                service.javaClass.getDeclaredField("mContext").apply { isAccessible = true }.set(service, this)
            } catch (e: ReflectiveOperationException) {
                println("$name keeps its own context: $e")
            }
        }
        return service
    }

    /** Once, before anything else. */
    fun prepare() = Fake.finish()
}

/** What Android sets up in a process that it starts for an app, and doesn't for this one. */
private object Fake {
    private val threadClass = Class.forName("android.app.ActivityThread")
    private val thread: Any = threadClass.getDeclaredConstructor().apply { isAccessible = true }.newInstance()

    init {
        set(threadClass, null, "sCurrentActivityThread", thread)
        set(threadClass, thread, "mSystemThread", true)
        optional("configuration") {
            // Some Samsung phones ask for it when the screen's size is read.
            val inner = Class.forName("android.app.ActivityThreadInternal")
            val made = Class.forName("android.app.ConfigurationController").getDeclaredConstructor(inner)
                .apply { isAccessible = true }.newInstance(thread)
            set(threadClass, thread, "mConfigurationController", made)
        }
    }

    fun systemContext(): Context =
        threadClass.getDeclaredMethod("getSystemContext").invoke(thread) as Context

    fun finish() {
        // On Onyx readers this breaks the mirror.
        if (!Build.BRAND.equals("ONYX", ignoreCase = true)) optional("app info") {
            val type = Class.forName("android.app.ActivityThread\$AppBindData")
            val data = type.getDeclaredConstructor().apply { isAccessible = true }.newInstance()
            set(type, data, "appInfo", ApplicationInfo().apply { packageName = ShellContext.PACKAGE })
            set(threadClass, thread, "mBoundApplication", data)
        }
        optional("app") {
            val app = Instrumentation.newApplication(Application::class.java, ShellContext)
            set(threadClass, thread, "mInitialApplication", app)
        }
    }

    private fun set(type: Class<*>, on: Any?, name: String, value: Any) =
        type.getDeclaredField(name).apply { isAccessible = true }.set(on, value)

    /** Without these most phones work all the same. */
    private fun optional(what: String, work: () -> Unit) {
        try {
            work()
        } catch (e: Exception) {
            println("no $what: $e")
        } catch (e: LinkageError) {
            println("no $what: $e")
        }
    }
}
