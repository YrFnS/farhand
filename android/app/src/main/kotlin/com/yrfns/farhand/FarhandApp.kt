package com.yrfns.farhand

import android.app.Activity
import android.app.Application
import android.os.Bundle
import com.yrfns.farhand.files.TransferBook
import com.yrfns.farhand.files.WantedFiles
import com.yrfns.farhand.host.HostStarter
import com.yrfns.farhand.lock.AppLock
import com.yrfns.farhand.node.Approvals
import com.yrfns.farhand.node.Channels
import com.yrfns.farhand.node.NodeHolder
import com.yrfns.farhand.node.Notices
import com.yrfns.farhand.settings.AppPrefs

/** Owns the parts that live as long as the process. */
class FarhandApp : Application(), HostStarter {
    lateinit var prefs: AppPrefs
        private set
    lateinit var lock: AppLock
        private set
    lateinit var host: HostGate
        private set
    lateinit var node: NodeHolder
        private set
    lateinit var approvals: Approvals
        private set
    lateinit var transfers: TransferBook
        private set

    override fun onCreate() {
        super.onCreate()
        prefs = AppPrefs(this)
        lock = AppLock(this, prefs)
        host = hostGate(this)
        Channels.create(this)
        node = NodeHolder(this, host, prefs)
        approvals = Approvals(this, node)
        transfers = TransferBook(this, node, prefs)
        WantedFiles(this, node, host)
        Notices(this, node, approvals)
        registerActivityLifecycleCallbacks(Screens())
        node.refresh()
    }

    /** The owner's switch. It also decides whether the phone's start brings the node up. */
    fun stayReachable(on: Boolean) {
        prefs.reachable = on
        host.stayReachable(on)
    }

    /** For whoever hears that the phone has started, or that Android brought the process back. */
    override fun startHost() = node.refresh()

    /** Counts the screens that show, over all activities. */
    private inner class Screens : ActivityLifecycleCallbacks {
        private var started = 0

        override fun onActivityStarted(activity: Activity) {
            started++
            node.visible(true)
        }

        override fun onActivityStopped(activity: Activity) {
            started--
            if (started > 0) return
            node.visible(false)
            // Turning the phone also stops the screen, for a moment.
            if (!activity.isChangingConfigurations) lock.left()
        }

        override fun onActivityCreated(activity: Activity, savedInstanceState: Bundle?) = Unit
        override fun onActivityResumed(activity: Activity) = Unit
        override fun onActivityPaused(activity: Activity) = Unit
        override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) = Unit
        override fun onActivityDestroyed(activity: Activity) = Unit
    }
}
