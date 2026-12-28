package com.yrfns.farhand.viewer

import android.view.HapticFeedbackConstants
import com.yrfns.farhand.core.PointerButton
import com.yrfns.farhand.core.PointerLook
import com.yrfns.farhand.core.Screen
import com.yrfns.farhand.core.TouchPhase
import com.yrfns.farhand.input.Hands
import com.yrfns.farhand.input.StickyKeys
import com.yrfns.farhand.ui.dp

/** Carries out gestures: on the other device, or on the view of it. */
class RemoteHands(
    private val stage: Stage,
    private val link: ViewerLink,
    private val sticky: StickyKeys,
    private val switchScreen: (Int) -> Unit,
    /** The pointer went somewhere else, so typing starts anew there. */
    private val clicked: () -> Unit,
) : Hands {
    private val view get() = stage.view
    private val slack = stage.context.dp(16).toFloat()
    private val margin = stage.context.dp(64).toFloat()
    var screen: Screen? = null

    /** Where the pointer is, as far as this phone knows: only its own moves are counted. */
    var pointer = Spot(0.5f, 0.5f)
        private set

    private val drawn = DrawnPointer()
    private var picture: PointerPicture? = null

    /** With each session, and when the rights change. */
    fun drawPointer(on: Boolean) {
        link.pointerApart(on)
        drawn.start(on)
        picture = null
        show()
    }

    fun pointerLooks(look: PointerLook, picture: PointerPicture?) {
        this.picture = picture
        if (drawn.looks(look)) placePointer() else show()
    }

    private fun show() = stage.pointer(drawn.on, pointer.takeIf { drawn.shows }, drawn.look, picture)

    override val zoomed get() = view.zoomed

    override fun holds(x: Float, y: Float) = view.holds(x, y, slack)

    override fun pointerTo(x: Float, y: Float) = goTo(view.spot(x, y))

    private fun goTo(spot: Spot) {
        val screen = screen ?: return
        pointer = spot
        link.input { pointerTo(screen.id, spot.x, spot.y) }
        drawn.placed()
        show()
    }

    /** Puts the pointer where this phone thinks it is, so that both agree. */
    fun placePointer() = goTo(pointer)

    /**
     * With the whole picture in sight the other device moves the pointer, which also works in
     * games and across its screens. Zoomed in, or with the pointer drawn here, this phone must
     * know its place, which only a place sent from here is sure to be.
     */
    override fun pointerBy(dx: Float, dy: Float) {
        val screen = screen ?: return
        if (!view.ready) return
        val right = dx / view.shownWidth
        val down = dy / view.shownHeight
        val next = Spot((pointer.x + right).coerceIn(0f, 1f), (pointer.y + down).coerceIn(0f, 1f))
        if (view.zoomed || drawn.needsPlaces) {
            goTo(next)
            if (!view.zoomed) return
            view.follow(next, margin)
            stage.place()
        } else {
            pointer = next
            drawn.movedBy()
            link.input { pointerBy(right * screen.width, down * screen.height) }
        }
    }

    override fun button(button: PointerButton, down: Boolean) {
        if (down) {
            clicked()
            sticky.buttonDown()
        }
        link.input { button(button, down) }
        if (!down) sticky.buttonUp()
    }

    override fun scroll(dx: Float, dy: Float) = link.input { scroll(dx, dy) }

    override fun touch(id: Int, phase: TouchPhase, x: Float, y: Float) {
        val screen = screen ?: return
        val spot = view.spot(x, y)
        if (phase == TouchPhase.Down) clicked()
        pointer = spot
        drawn.touched()
        show()
        link.input { touch(id, phase, screen.id, spot.x, spot.y) }
    }

    override fun switchScreen(step: Int) = switchScreen.invoke(step)

    override fun zoom(factor: Float, x: Float, y: Float) {
        view.zoomBy(factor, x, y)
        stage.place()
    }

    override fun pan(dx: Float, dy: Float) {
        view.panBy(dx, dy)
        stage.place()
    }

    override fun resetView() {
        view.reset()
        stage.place()
        feel()
    }

    override fun feel() {
        stage.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
    }
}
