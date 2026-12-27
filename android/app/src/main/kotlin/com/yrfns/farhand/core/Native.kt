@file:JvmName("Native")

package com.yrfns.farhand.core

// Written in `crates/android`. A handle is a number the core looks up, never
// a pointer: one that is closed or made up throws CoreException.

internal external fun nodeStart(
    context: Any,
    dataDir: String,
    appVersion: String,
    firstSettings: Settings,
    backend: HostBackend,
    events: NodeEvents,
): Long
internal external fun nodeDefaultSettings(): Settings
internal external fun nodeClose(node: Long)
internal external fun nodeId(node: Long): String
internal external fun nodeSettings(node: Long): Settings
internal external fun nodeSetSettings(node: Long, settings: Settings): Boolean
internal external fun nodeOpenPairing(node: Long): PairingOffer
internal external fun nodeClosePairing(node: Long)
internal external fun nodePairWithLink(node: Long, link: String)
internal external fun nodePairWithCode(node: Long, device: String, code: String)
internal external fun nodeNearby(node: Long): Array<NearbyDevice>
internal external fun nodeDevices(node: Long): Array<PairedDevice>
internal external fun nodeSetRights(node: Long, device: String, rights: Rights)
internal external fun nodeRename(node: Long, device: String, name: String)
internal external fun nodeUnpair(node: Long, device: String)
internal external fun nodeWake(node: Long, device: String)
internal external fun nodeNetworkChanged(node: Long)
internal external fun nodeAnswer(node: Long, approval: Long, yes: Boolean)
internal external fun nodeSessions(node: Long): Array<SessionStatus>
internal external fun nodeEnd(node: Long, session: Long)
internal external fun nodeStopAll(node: Long)
internal external fun nodeSendFiles(node: Long, device: String, paths: Array<String>): LongArray
internal external fun nodeSendAgain(node: Long, transfer: Long): Long
internal external fun nodeCancelTransfer(node: Long, transfer: Long)
internal external fun nodeSendClipboard(node: Long, device: String, content: ClipboardContent)
internal external fun nodeConnect(node: Long, device: String, events: ViewerEvents): Long
internal external fun nodeBrowse(node: Long, device: String): Long

internal external fun browserList(browser: Long, path: String): Folder
internal external fun browserFetch(browser: Long, paths: Array<String>): Int
internal external fun browserClose(browser: Long)

internal external fun viewerId(viewer: Long): Long
internal external fun viewerStartVideo(viewer: Long, request: VideoRequest)
internal external fun viewerStopVideo(viewer: Long)
internal external fun viewerRequestKeyFrame(viewer: Long)
internal external fun viewerShown(viewer: Long, seq: Long)
internal external fun viewerSetAudio(viewer: Long, on: Boolean)
internal external fun viewerSetPointerApart(viewer: Long, apart: Boolean)
internal external fun viewerSetOwnScreen(viewer: Long, width: Int, height: Int, scale: Int, fps: Int)
internal external fun viewerDropOwnScreen(viewer: Long)
internal external fun viewerSetDarkScreen(viewer: Long, on: Boolean)
internal external fun viewerPickFiles(viewer: Long)
internal external fun viewerPower(viewer: Long, act: Int)
internal external fun viewerPointerTo(viewer: Long, screen: Int, x: Float, y: Float)
internal external fun viewerPointerBy(viewer: Long, dx: Float, dy: Float)
internal external fun viewerButton(viewer: Long, button: Int, down: Boolean)
internal external fun viewerScroll(viewer: Long, dx: Float, dy: Float)
internal external fun viewerTouch(viewer: Long, id: Int, phase: Int, screen: Int, x: Float, y: Float)
internal external fun viewerKey(viewer: Long, usage: Int, down: Boolean)
internal external fun viewerText(viewer: Long, text: String)
internal external fun viewerSystem(viewer: Long, key: Int)
internal external fun viewerReleaseAll(viewer: Long)
internal external fun viewerClose(viewer: Long)

internal external fun clipboardChanged(watch: Long, content: ClipboardContent)

internal external fun qrRead(luma: ByteArray, width: Int, height: Int, stride: Int): String?
internal external fun qrDraw(text: String): Array<BooleanArray>

/**
 * The core's side of [Clipboard.watch]. Calls that come after the core has
 * stopped listening do nothing.
 */
internal class ClipboardWatch(private val watch: Long) : OnClipboard {
    override fun changed(content: ClipboardContent) = clipboardChanged(watch, content)
}
