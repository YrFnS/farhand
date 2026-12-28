package com.yrfns.farhand.viewer

import android.graphics.Bitmap
import java.nio.ByteBuffer

/** A PC's own picture of its pointer. The core has checked that the numbers fit each other. */
class PointerPicture(
    val width: Int,
    val height: Int,
    val hotX: Int,
    val hotY: Int,
    scale: Int,
    data: ByteBuffer,
) {
    /** How large one of its pixels is here, so that it is as large as on the PC's own screen. */
    val dp = 100f / scale
    /** As Android counts them: how solid, then red, green and blue. */
    val colours = IntArray(width * height) {
        val rgba = IntArray(4) { data.get().toInt() and 0xFF }
        (rgba[3] shl 24) or (rgba[0] shl 16) or (rgba[1] shl 8) or rgba[2]
    }

    fun bitmap(): Bitmap = Bitmap.createBitmap(colours, width, height, Bitmap.Config.ARGB_8888)
}
