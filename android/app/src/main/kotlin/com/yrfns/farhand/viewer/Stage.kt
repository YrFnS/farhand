package com.yrfns.farhand.viewer

import android.content.Context
import android.graphics.Rect
import android.view.Gravity
import android.view.InputDevice
import android.view.MotionEvent
import android.view.PointerIcon
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.widget.FrameLayout
import com.yrfns.farhand.core.PointerLook

/**
 * The room the other device's picture lies in. Zooming and moving happen here, with the picture
 * that is there: nothing is asked of the other device, so it follows the fingers at once.
 */
class Stage(context: Context, private val surface: (SurfaceHolder?) -> Unit) : FrameLayout(context) {
    val view = ViewTransform()
    private val picture = SurfaceView(context)
    private var covered = 0f
    private val drawn = PointerView(context).apply { visibility = GONE }
    /** Where the other PC's pointer is, when it is drawn here and shows. */
    private var spot: Spot? = null
    private var ownPointer = true
    var pointer: PointerInput? = null
    /** The picture has stayed where it is for a moment. */
    var settled: () -> Unit = {}
    private val settle = Runnable { if (view.ready) settled() }

    init {
        // Everything is placed by hand, from the left in every language, like the remote screen.
        layoutDirection = LAYOUT_DIRECTION_LTR
        addView(picture, LayoutParams(1, 1, Gravity.TOP or Gravity.LEFT))
        addView(drawn, LayoutParams(drawn.side, drawn.side, Gravity.TOP or Gravity.LEFT))
        picture.pivotX = 0f
        picture.pivotY = 0f
        picture.holder.addCallback(object : SurfaceHolder.Callback {
            override fun surfaceCreated(holder: SurfaceHolder) = surface(holder)
            override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) = Unit
            override fun surfaceDestroyed(holder: SurfaceHolder) = surface(null)
        })
    }

    fun picture(width: Int, height: Int) {
        if (width <= 0 || height <= 0) return
        view.picture(width, height)
        place()
    }

    /** The phone's keyboard hides this much from the bottom. `focus` is kept in sight. */
    fun covered(bottom: Float, focus: Spot) {
        if (bottom == covered) return
        val more = bottom > covered
        covered = bottom
        view.room(width.toFloat(), height.toFloat(), covered)
        if (more) view.follow(focus, height * NEAR)
        place()
    }

    /** Puts the picture where [view] says. The view is laid out once at zoom 1 and then only moved. */
    fun place() {
        if (!view.ready) return
        val width = Math.round(view.shownWidth / view.zoom)
        val height = Math.round(view.shownHeight / view.zoom)
        val now = picture.layoutParams
        if (now.width != width || now.height != height) {
            picture.layoutParams = LayoutParams(width, height, Gravity.TOP or Gravity.LEFT)
        }
        picture.translationX = view.left
        picture.translationY = view.top
        picture.scaleX = view.zoom
        picture.scaleY = view.zoom
        point()
        removeCallbacks(settle)
        postDelayed(settle, SETTLE_MILLIS)
    }

    /** `here` says that the other PC's pointer is drawn here and not in the picture. */
    fun pointer(here: Boolean, at: Spot?, look: PointerLook, picture: PointerPicture?) {
        ownPointer = !here
        spot = at
        drawn.look = look
        drawn.picture = picture
        point()
    }

    private fun point() {
        val at = spot
        drawn.visibility = if (at != null && view.ready) VISIBLE else GONE
        if (at == null) return
        drawn.translationX = view.left + at.x * view.shownWidth - drawn.side / 2f
        drawn.translationY = view.top + at.y * view.shownHeight - drawn.side / 2f
    }

    /** With a mouse on this phone there would be two pointers. */
    override fun onResolvePointerIcon(event: MotionEvent, pointerIndex: Int): PointerIcon? =
        if (ownPointer) super.onResolvePointerIcon(event, pointerIndex)
        else PointerIcon.getSystemIcon(context, PointerIcon.TYPE_NULL)

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        // Fingers, pens and mice come at once and not in step with this phone's screen.
        requestUnbufferedDispatch(InputDevice.SOURCE_CLASS_POINTER)
    }

    override fun onSizeChanged(width: Int, height: Int, oldWidth: Int, oldHeight: Int) {
        super.onSizeChanged(width, height, oldWidth, oldHeight)
        view.room(width.toFloat(), height.toFloat(), covered)
        // The other device's edges must be reachable without Android taking the swipe for Back.
        systemGestureExclusionRects = listOf(Rect(0, 0, width, height))
        // A layout asked for in the middle of one is lost.
        post(::place)
    }

    @Suppress("ClickableViewAccessibility") // It is a picture of a screen, with nothing in it to announce.
    override fun onTouchEvent(event: MotionEvent) = pointer?.touch(event) ?: false

    override fun onGenericMotionEvent(event: MotionEvent) = pointer?.generic(event) ?: false

    private companion object {
        /** How far from the edge the place being typed at stays, as a part of the height. */
        const val NEAR = 0.12f
        const val SETTLE_MILLIS = 250L
    }
}
