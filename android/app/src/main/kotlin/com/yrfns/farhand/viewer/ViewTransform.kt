package com.yrfns.farhand.viewer

import kotlin.math.max
import kotlin.math.min

/** A place in the remote picture, from 0 to 1 each way. */
data class Spot(val x: Float, val y: Float)

/**
 * Where the remote picture sits on this phone. At zoom 1 all of it shows, as large as fits, with
 * bars beside it if the shapes differ. The middle of the view is kept as a place in the picture,
 * so it survives a turned phone and a changed picture.
 */
class ViewTransform {
    private var width = 0f
    private var height = 0f
    private var pictureWidth = 0f
    private var pictureHeight = 0f
    private var centreX = 0.5f
    private var centreY = 0.5f

    /** How much of the room's bottom the phone's keyboard hides. */
    private var covered = 0f

    var zoom = 1f
        private set

    val ready get() = width > 0 && height > 0 && pictureWidth > 0 && pictureHeight > 0

    /** This phone's pixels for each pixel of the picture. */
    val scale get() = if (ready) fit() * zoom else 1f
    val shownWidth get() = pictureWidth * scale
    val shownHeight get() = pictureHeight * scale
    val left get() = place(width, shownWidth, centreX)
    val top get() = place(free, shownHeight, centreY)
    val zoomed get() = zoom > 1.001f

    /** Below 1 only while the keyboard is up, so that the whole picture fits above it. */
    val minZoom get() = min(1f, min(width / pictureWidth, free / pictureHeight) / fit())
    val maxZoom get() = max(MIN_CLOSEUP, PIXELS_CLOSEUP / fit()).coerceAtMost(MAX_CLOSEUP)

    private val free get() = max(1f, height - covered)

    private fun fit() = min(width / pictureWidth, height / pictureHeight)

    fun room(width: Float, height: Float, covered: Float = 0f) {
        this.width = width
        this.height = height
        this.covered = covered.coerceIn(0f, max(0f, height - 1))
        settle()
    }

    fun picture(width: Int, height: Int) {
        pictureWidth = width.toFloat()
        pictureHeight = height.toFloat()
        settle()
    }

    /** The place of the picture under `x`, `y` stays under them. */
    fun zoomBy(factor: Float, x: Float, y: Float) {
        if (!ready || !factor.isFinite() || factor <= 0) return
        val under = spotUnclamped(x, y)
        zoom = (zoom * factor).coerceIn(minZoom, maxZoom)
        centreX = under.x + (width / 2 - x) / shownWidth
        centreY = under.y + (free / 2 - y) / shownHeight
        settle()
    }

    fun panBy(dx: Float, dy: Float) {
        if (!ready) return
        centreX -= dx / shownWidth
        centreY -= dy / shownHeight
        settle()
    }

    fun reset() {
        zoom = 1f
        centreX = 0.5f
        centreY = 0.5f
        settle()
    }

    /** The place in the picture under a finger, at the nearest edge when it is beside it. */
    fun spot(x: Float, y: Float): Spot {
        if (!ready) return Spot(0f, 0f)
        val at = spotUnclamped(x, y)
        return Spot(at.x.coerceIn(0f, 1f), at.y.coerceIn(0f, 1f))
    }

    /** Whether a finger is on the picture, or no further than `slack` beside it. */
    fun holds(x: Float, y: Float, slack: Float): Boolean =
        ready && x >= left - slack && x <= left + shownWidth + slack &&
            y >= top - slack && y <= top + shownHeight + slack

    /** Moves the view just enough that `spot` is at least `margin` away from its edges. */
    fun follow(spot: Spot, margin: Float) {
        if (!ready) return
        centreX += lack(left + spot.x * shownWidth, width, margin) / shownWidth
        centreY += lack(top + spot.y * shownHeight, free, margin) / shownHeight
        settle()
    }

    private fun lack(at: Float, room: Float, margin: Float): Float {
        val edge = min(margin, room / 2)
        return when {
            at < edge -> at - edge
            at > room - edge -> at - (room - edge)
            else -> 0f
        }
    }

    private fun spotUnclamped(x: Float, y: Float) =
        Spot((x - left) / shownWidth, (y - top) / shownHeight)

    private fun place(room: Float, size: Float, centre: Float): Float =
        if (size <= room) (room - size) / 2 else (room / 2 - centre * size).coerceIn(room - size, 0f)

    private fun settle() {
        if (!ready) return
        zoom = zoom.coerceIn(minZoom, maxZoom)
        centreX = settle(centreX, width, shownWidth)
        centreY = settle(centreY, free, shownHeight)
    }

    private fun settle(centre: Float, room: Float, size: Float): Float {
        val half = room / 2 / size
        return if (size <= room) 0.5f else centre.coerceIn(half, max(half, 1 - half))
    }

    private companion object {
        const val MIN_CLOSEUP = 4f
        /** Closer than four phone pixels for one remote pixel shows nothing more. */
        const val PIXELS_CLOSEUP = 4f
        const val MAX_CLOSEUP = 16f
    }
}
