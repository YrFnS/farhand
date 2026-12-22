package com.yrfns.farhand.core

private class Photo(val width: Int, val height: Int, val stride: Int) {
    // The last row stops at its last pixel, as a camera's does.
    val luma = ByteArray(stride * (height - 1) + width) { 200.toByte() }
}

/** The code drawn `scale` pixels to the square, somewhere in a grey picture. */
private fun photo(text: String, width: Int, height: Int, stride: Int, scale: Int): Photo {
    val code = Node.drawQr(text)
    val photo = Photo(width, height, stride)
    val left = (width - code.size * scale) / 3
    val top = (height - code.size * scale) / 2
    check(left >= 4 * scale && top >= 4 * scale) { "the code doesn't fit the picture" }
    for (y in 0 until code.size * scale) for (x in 0 until code.size * scale) {
        if (code[y / scale][x / scale]) photo.luma[(top + y) * stride + left + x] = 30
    }
    return photo
}

private fun Photo.read() = Node.readQr(luma, width, height, stride)

internal fun qrCodes() {
    // About as long as a pairing link gets.
    val link = "farhand://pair/" + DEVICE + "?at=" +
        "192.0.2.17:47800,[2001:db8::1234:5678:9abc:def0]:47800,".repeat(2) + "&key=" +
        "Q".repeat(32)
    for ((width, height, scale) in listOf(
        Triple(640, 480, 3), Triple(1280, 720, 8), Triple(1920, 1080, 10), Triple(1080, 1920, 6),
        // Too small to read once the picture is made smaller.
        Triple(3840, 2160, 3), Triple(3840, 2160, 20),
    )) {
        val photo = photo(link, width, height, width + 64, scale)
        photo.read()
        val start = System.nanoTime()
        repeat(3) { same(link, photo.read(), "$width x $height at $scale") }
        val millis = (System.nanoTime() - start) / 3_000_000.0
        println("        QR in $width x $height at $scale px: ${"%.1f".format(millis)} ms")
    }
    val arabic = "هاتف 📱"
    same(arabic, photo(arabic, 400, 400, 400, 5).read())
    same(null, Photo(1280, 720, 1280).read(), "an empty picture")
    val noise = Photo(1920, 1080, 1920)
    java.util.Random(1).nextBytes(noise.luma)
    same(null, noise.read(), "noise")
    same(null, Node.readQr(ByteArray(1), 1, 1, 1))

    throws<CoreException>("smaller than it says") { Node.readQr(ByteArray(99), 10, 10, 10) }
    throws<CoreException>("smaller than it says") { Node.readQr(ByteArray(100), 10, 10, 9) }
    throws<CoreException>("smaller than it says") { Node.readQr(ByteArray(0), 0, 0, 0) }
    throws<CoreException>("smaller than it says") {
        Node.readQr(ByteArray(9), Int.MAX_VALUE, Int.MAX_VALUE, Int.MAX_VALUE)
    }
    throws<CoreException>("width") { Node.readQr(ByteArray(9), -1, 1, 1) }
    throws<CoreException>("too long") { Node.drawQr("x".repeat(5_000)) }
}
