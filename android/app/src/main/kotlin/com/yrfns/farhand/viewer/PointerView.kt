package com.yrfns.farhand.viewer

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.view.View
import com.yrfns.farhand.core.PointerLook
import com.yrfns.farhand.ui.dp

/** A PC's pointer: white with a dark edge, so that it shows on everything. */
class PointerView(context: Context) : View(context) {
    private val unit = context.dp(1).toFloat()
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    /** The spot it points with is in the middle of the view. */
    val side = context.dp(SIDE)

    var look = PointerLook.Arrow
        set(value) {
            if (field == value) return
            field = value
            invalidate()
        }

    /** Instead of [look], from a PC that can't name it. */
    var picture: PointerPicture? = null
        set(value) {
            if (field === value) return
            field = value
            bitmap = value?.bitmap()
            invalidate()
        }
    private var bitmap: Bitmap? = null
    private val place = RectF()
    private val smooth = Paint(Paint.FILTER_BITMAP_FLAG)

    init {
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
    }

    override fun onDraw(canvas: Canvas) {
        canvas.translate(width / 2f, height / 2f)
        canvas.scale(unit, unit)
        val picture = picture
        val bitmap = bitmap
        if (picture != null && bitmap != null) {
            val left = -picture.hotX * picture.dp
            val top = -picture.hotY * picture.dp
            place.set(left, top, left + picture.width * picture.dp, top + picture.height * picture.dp)
            canvas.drawBitmap(bitmap, null, place, smooth)
            return
        }
        when (look) {
            PointerLook.Arrow -> body(canvas, ARROW)
            PointerLook.Hidden -> Unit
            PointerLook.Text -> lines(canvas, TEXT)
            PointerLook.Hand -> body(canvas, HAND)
            PointerLook.Cross -> lines(canvas, CROSS)
            PointerLook.Move -> {
                lines(canvas, BOTH_WAYS)
                turned(canvas, 90f)
            }
            PointerLook.LeftRight -> lines(canvas, BOTH_WAYS)
            PointerLook.UpDown -> turned(canvas, 90f)
            PointerLook.Falling -> turned(canvas, 45f)
            PointerLook.Rising -> turned(canvas, -45f)
            PointerLook.Forbidden -> lines(canvas, FORBIDDEN)
            PointerLook.Wait -> lines(canvas, CLOCK)
            PointerLook.Busy -> beside(canvas, CLOCK)
            PointerLook.Help -> beside(canvas, QUESTION)
        }
    }

    private fun body(canvas: Canvas, path: Path) {
        draw(canvas, path, Paint.Style.STROKE, EDGE, 2.4f)
        draw(canvas, path, Paint.Style.FILL, Color.WHITE, 0f)
    }

    private fun lines(canvas: Canvas, path: Path) {
        draw(canvas, path, Paint.Style.STROKE, EDGE, 4f)
        draw(canvas, path, Paint.Style.STROKE, Color.WHITE, 1.8f)
    }

    private fun draw(canvas: Canvas, path: Path, style: Paint.Style, colour: Int, width: Float) {
        paint.style = style
        paint.color = colour
        paint.strokeWidth = width
        canvas.drawPath(path, paint)
    }

    private fun turned(canvas: Canvas, degrees: Float) {
        canvas.save()
        canvas.rotate(degrees)
        lines(canvas, BOTH_WAYS)
        canvas.restore()
    }

    private fun beside(canvas: Canvas, sign: Path) {
        body(canvas, ARROW)
        canvas.save()
        canvas.translate(16f, 6f)
        canvas.scale(0.6f, 0.6f)
        lines(canvas, sign)
        canvas.restore()
    }

    /** In dp from the spot it points with. */
    private companion object {
        /** Room for the largest picture, whichever of its corners it points with. */
        const val SIDE = 2 * 96
        const val EDGE = 0xFF101A1D.toInt()

        val ARROW = closed(0f, 0f, 0f, 17f, 4f, 13.2f, 6.6f, 19f, 9.2f, 17.9f, 6.7f, 12.2f, 12f, 12.2f)
        val HAND = closed(
            -1.6f, 1f, 0f, 0f, 1.6f, 1f, 1.6f, 8f, 9f, 9.6f, 10f, 11.4f, 8.6f, 19f,
            0f, 19f, -6f, 12.6f, -5f, 10.8f, -1.6f, 12.4f,
        )
        val TEXT = Path().apply {
            line(0f, -8f, 0f, 8f)
            line(-3f, -9f, 0f, -8f, 3f, -9f)
            line(-3f, 9f, 0f, 8f, 3f, 9f)
        }
        val CROSS = Path().apply {
            line(-9f, 0f, 9f, 0f)
            line(0f, -9f, 0f, 9f)
        }
        val BOTH_WAYS = Path().apply {
            line(-9f, 0f, 9f, 0f)
            line(-5.5f, -3.5f, -9f, 0f, -5.5f, 3.5f)
            line(5.5f, -3.5f, 9f, 0f, 5.5f, 3.5f)
        }
        val FORBIDDEN = Path().apply {
            addCircle(0f, 0f, 8f, Path.Direction.CW)
            line(-5.6f, -5.6f, 5.6f, 5.6f)
        }
        val CLOCK = Path().apply {
            addCircle(0f, 0f, 8f, Path.Direction.CW)
            line(0f, -4.5f, 0f, 0f, 3.5f, 2f)
        }
        val QUESTION = Path().apply {
            line(-4f, -4f, -2.5f, -7f, 2.5f, -7f, 4f, -4f, 0f, 0f, 0f, 3f)
            line(0f, 7f, 0f, 7.2f)
        }

        fun closed(vararg at: Float) = Path().apply {
            line(*at)
            close()
        }

        fun Path.line(vararg at: Float) {
            moveTo(at[0], at[1])
            for (i in 2 until at.size step 2) lineTo(at[i], at[i + 1])
        }
    }
}
