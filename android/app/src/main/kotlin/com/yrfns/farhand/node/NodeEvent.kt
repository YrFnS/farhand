package com.yrfns.farhand.node

import com.yrfns.farhand.core.EndReason
import com.yrfns.farhand.core.PairedDevice
import com.yrfns.farhand.core.TransferStatus

/** What the holder tells the app's screens, on the main thread. */
sealed interface NodeEvent {
    /** Started, stopped, failed or restarted. */
    data object State : NodeEvent
    data object Devices : NodeEvent
    data object Nearby : NodeEvent
    data object Sessions : NodeEvent
    /** What this phone offers as a device to control. */
    data object Host : NodeEvent
    data class SessionEnded(val id: Long, val reason: EndReason) : NodeEvent
    data class Paired(val device: PairedDevice) : NodeEvent
    data class PairingFailed(val reason: String) : NodeEvent
    data object PairingClosed : NodeEvent
    data class Asked(val id: Long, val device: String, val name: String) : NodeEvent
    data class AskedOver(val id: Long) : NodeEvent
    data class Transfer(val status: TransferStatus) : NodeEvent
    data class FilesWanted(val device: String) : NodeEvent
    data class Notice(val text: String) : NodeEvent
}
