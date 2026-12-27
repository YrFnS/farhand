package com.yrfns.farhand.node

import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings.Global
import com.yrfns.farhand.HostGate
import com.yrfns.farhand.R
import com.yrfns.farhand.core.CoreException
import com.yrfns.farhand.core.EndReason
import com.yrfns.farhand.core.NearbyDevice
import com.yrfns.farhand.core.Node
import com.yrfns.farhand.core.NodeEvents
import com.yrfns.farhand.core.PairedDevice
import com.yrfns.farhand.core.Role
import com.yrfns.farhand.core.SessionStatus
import com.yrfns.farhand.core.Settings
import com.yrfns.farhand.core.TransferStatus
import com.yrfns.farhand.settings.AppPrefs
import com.yrfns.farhand.settings.checkName
import java.io.File
import java.util.concurrent.Executors

/**
 * The one node of this process. It runs while [NodeNeed] has a reason and stops a little after
 * the last one goes. Everything here is for the main thread; the core's calls are brought there.
 */
class NodeHolder(private val context: Context, private val host: HostGate, private val prefs: AppPrefs) {
    sealed interface State {
        data object Off : State
        data object Starting : State
        class On(val node: Node) : State
        class Failed(val reason: String) : State
    }

    private val main = Handler(Looper.getMainLooper())
    /** Starting binds sockets and closing waits for goodbyes. In turn, so that they never overlap. */
    private val worker = Executors.newSingleThreadExecutor { Thread(it, "node") }
    private val watchers = LinkedHashSet<(NodeEvent) -> Unit>()
    private val locks = Locks(context)
    private val network = NetworkWatch(context, main) { node?.let { quietly { it.networkChanged() } } }
    private var need = NodeNeed()
    /** Counts starts, so that the answer of one that isn't wanted any more is thrown away. */
    private var turn = 0
    private val stopLater = Runnable { if (!need.node) stop() }

    var state: State = State.Off
        private set
    var devices: List<PairedDevice> = emptyList()
        private set
    var nearby: List<NearbyDevice> = emptyList()
        private set
    var sessions: List<SessionStatus> = emptyList()
        private set

    val node: Node? get() = (state as? State.On)?.node

    init {
        prefs.watch { refresh() }
        host.watch { main.post { tell(NodeEvent.Host) } }
    }

    fun watch(watcher: (NodeEvent) -> Unit) {
        watchers += watcher
    }

    fun unwatch(watcher: (NodeEvent) -> Unit) {
        watchers -= watcher
    }

    /** Whether a screen of the app shows. */
    val isVisible get() = need.visible

    fun visible(visible: Boolean) = change(need.copy(visible = visible))
    fun transfers(count: Int) {
        if (count != need.transfers) change(need.copy(transfers = count))
    }
    fun refresh() = change(need)

    val wantsService get() = need.service
    val wantsReachable get() = need.reachable

    private fun change(new: NodeNeed) {
        // A start that failed is tried again when the owner comes back to the app.
        val cameBack = new.visible && !need.visible
        need = new.copy(reachable = prefs.reachable)
        main.removeCallbacks(stopLater)
        when {
            need.node -> if (state is State.Off || (state is State.Failed && cameBack)) start()
            state !is State.Off -> main.postDelayed(stopLater, LINGER_MILLIS)
        }
        NodeService.want(context, need.service)
        holdLocks()
    }

    /** Applies settings that wait for a new start. Ends every session. */
    fun restart() {
        stop()
        change(need)
    }

    /**
     * Runs a call to the core, and shows its reason if it refuses. Null when the node isn't on or
     * the call failed.
     */
    fun <T : Any> ask(call: (Node) -> T): T? {
        val node = node
        if (node == null) {
            tell(NodeEvent.Notice(context.getString(R.string.node_not_running)))
            return null
        }
        return try {
            call(node)
        } catch (e: CoreException) {
            tell(NodeEvent.Notice(e.message.orEmpty()))
            null
        }
    }

    /** Ends every session in which this phone is controlled. */
    fun stopControl() {
        ask { it.stopAll() }
    }

    fun device(id: String): PairedDevice? = devices.firstOrNull { it.id == id }

    /** It can be woken, and nothing shows that it is awake. */
    fun mayWake(device: PairedDevice): Boolean =
        device.canWake && nearby.none { it.id == device.id } && sessions.none { it.device == device.id }

    private fun start() {
        val mine = ++turn
        set(State.Starting)
        worker.execute {
            val result = try {
                val dataDir = File(context.noBackupFilesDir, "node").apply { mkdirs() }.path
                State.On(Node.start(context, dataDir, version(), firstSettings(), host.backend, Events(mine)))
            } catch (e: CoreException) {
                State.Failed(e.message.orEmpty())
            } catch (e: LinkageError) {
                State.Failed(context.getString(R.string.node_missing, e.message.orEmpty()))
            }
            main.post {
                if (mine == turn) started(result) else if (result is State.On) worker.execute { result.node.close() }
            }
        }
    }

    private fun started(result: State) {
        set(result)
        reload()
        change(need)
    }

    private fun stop() {
        turn++
        val old = node
        set(State.Off)
        if (old != null) worker.execute { old.close() }
        reload()
        holdLocks()
    }

    private fun set(new: State) {
        state = new
        network.watch(new is State.On)
        tell(NodeEvent.State)
    }

    private fun reload() {
        devices = node?.let { quietly { it.devices() } }.orEmpty()
        nearby = node?.let { quietly { it.nearby() } }.orEmpty()
        tell(NodeEvent.Devices)
        tell(NodeEvent.Nearby)
        reloadSessions()
    }

    private fun reloadSessions() {
        sessions = node?.let { quietly { it.sessions() } }.orEmpty()
        host.controlledBy(sessions.filter { it.role == Role.Host }.map { it.name }, ::stopControl)
        tell(NodeEvent.Sessions)
        if (need.sessions != sessions.size) change(need.copy(sessions = sessions.size))
    }

    private fun holdLocks() {
        val discoverable = node?.let { quietly { it.settings.discoverable } } == true
        val session = sessions.isNotEmpty()
        locks.hold(nearby = discoverable, session = session, work = session || need.transfers > 0)
    }

    private fun tell(event: NodeEvent) = watchers.toList().forEach { it(event) }

    /** The node may have been closed under us, which its own events will say. */
    private fun <T> quietly(call: () -> T): T? = try {
        call()
    } catch (_: CoreException) {
        null
    }

    private fun firstSettings(): Settings {
        // The core takes no name that is empty or too long, and then wouldn't start.
        val name = listOf(Global.getString(context.contentResolver, Global.DEVICE_NAME), Build.MODEL)
            .firstNotNullOfOrNull { checkName(it.orEmpty()) } ?: "Android"
        // The core writes here and TransferBook moves what is whole to the public Downloads.
        val received = received(context).apply { mkdirs() }
        return Node.defaultSettings().copy(deviceName = name, downloadDir = received.path)
    }

    private fun version() = context.packageManager.getPackageInfo(context.packageName, 0).versionName ?: "?"

    /** Called from the core's threads. */
    private inner class Events(private val turn: Int) : NodeEvents {
        private fun onMain(act: () -> Unit) {
            main.post { if (turn == this@NodeHolder.turn) act() }
        }

        private fun pass(event: NodeEvent) = onMain { tell(event) }

        override fun approval(id: Long, device: String, name: String) = pass(NodeEvent.Asked(id, device, name))
        override fun approvalOver(id: Long) = pass(NodeEvent.AskedOver(id))
        override fun paired(device: PairedDevice) = onMain {
            reload()
            tell(NodeEvent.Paired(device))
        }
        override fun pairingFailed(reason: String) = pass(NodeEvent.PairingFailed(reason))
        override fun pairingClosed() = pass(NodeEvent.PairingClosed)
        override fun devicesChanged() = onMain {
            devices = node?.let { quietly { it.devices() } }.orEmpty()
            tell(NodeEvent.Devices)
        }
        override fun nearbyChanged() = onMain {
            nearby = node?.let { quietly { it.nearby() } }.orEmpty()
            tell(NodeEvent.Nearby)
        }
        override fun sessionStarted(session: SessionStatus) = onMain { reloadSessions() }
        override fun sessionEnded(id: Long, reason: EndReason) = onMain {
            tell(NodeEvent.SessionEnded(id, reason))
            reloadSessions()
        }
        override fun transfer(status: TransferStatus) = pass(NodeEvent.Transfer(status))
        override fun filesWanted(device: String) = pass(NodeEvent.FilesWanted(device))
        override fun notice(text: String) = pass(NodeEvent.Notice(text))
    }

    companion object {
        /** Going from one screen to another isn't leaving. */
        private const val LINGER_MILLIS = 10_000L

        /** Where the core puts received files, unless its settings say otherwise. */
        fun received(context: Context) = File(context.filesDir, "received")
    }
}
