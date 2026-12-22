package com.yrfns.farhand.pair

import android.content.Context
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.view.View
import kotlin.math.min

/** A QR code, dark on white by day and night, because many cameras read nothing else. */
class QrView(context: Context, private val squares: Array<BooleanArray>) : View(context) {
    private val dark = Paint().apply { color = Color.BLACK }

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val width = MeasureSpec.getSize(widthMeasureSpec)
        val height = MeasureSpec.getSize(heightMeasureSpec)
        val side = if (MeasureSpec.getMode(heightMeasureSpec) == MeasureSpec.UNSPECIFIED) width else min(width, height)
        setMeasuredDimension(side, side)
    }

    override fun onDraw(canvas: Canvas) {
        canvas.drawColor(Color.WHITE)
        if (squares.isEmpty()) return
        // Whole pixels for each square, so that no line is blurred.
        val square = min(width, height) / (squares.size + 2 * BORDER)
        val start = (min(width, height) - square * squares.size) / 2f
        for ((y, row) in squares.withIndex()) for ((x, on) in row.withIndex()) {
            if (!on) continue
            val left = start + x * square
            val top = start + y * square
            canvas.drawRect(left, top, left + square, top + square, dark)
        }
    }

    private companion object {
        /** Squares of white that a reader needs around the code. */
        const val BORDER = 4
    }
}
