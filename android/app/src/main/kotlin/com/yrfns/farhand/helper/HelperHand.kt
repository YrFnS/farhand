package com.yrfns.farhand.helper

import com.yrfns.farhand.core.BackendException
import com.yrfns.farhand.core.SystemKey
import com.yrfns.farhand.core.TouchPhase
import com.yrfns.farhand.host.Hand
import com.yrfns.farhand.host.HostReport
import com.yrfns.farhand.host.KeyTable

/** Touches and types through the helper, which does it in [ShellHand]. */
internal class HelperHand(private val wire: Wire) : Hand {
    override fun finger(id: Int, phase: TouchPhase, x: Float, y: Float) = send(Kind.Finger) {
        writeShort(id)
        writeByte(phase.ordinal)
        writeFloat(x)
        writeFloat(y)
    }

    override fun hover(x: Float, y: Float) = send(Kind.Hover) {
        writeFloat(x)
        writeFloat(y)
    }

    override fun middle(down: Boolean, x: Float, y: Float) = send(Kind.Middle) {
        writeBoolean(down)
        writeFloat(x)
        writeFloat(y)
    }

    override fun forward(down: Boolean) = key(KeyTable.FORWARD, down)

    override fun wheel(x: Float, y: Float, dx: Float, dy: Float) = send(Kind.Wheel) {
        writeFloat(x)
        writeFloat(y)
        writeFloat(dx)
        writeFloat(dy)
    }

    override fun key(usage: Int, down: Boolean) = send(Kind.Key) {
        writeInt(usage)
        writeBoolean(down)
    }

    override fun text(text: String) {
        // A piece never ends in the middle of a letter of two halves.
        var at = 0
        while (at < text.length) {
            var end = (at + PIECE).coerceAtMost(text.length)
            if (end < text.length && text[end - 1].isHighSurrogate()) end--
            val piece = text.substring(at, end)
            send(Kind.Text) { writeText(piece) }
            at = end
        }
    }

    override fun system(key: SystemKey) = send(Kind.System) { writeByte(key.ordinal) }
    override fun release() = send(Kind.Release) {}

    /** The helper lets go of everything when the connection ends. */
    override fun close() = wire.close()

    private fun send(kind: Kind, write: java.io.DataOutputStream.() -> Unit) =
        lostOnError { wire.send(kind, write) }

    companion object {
        /** Up to three bytes a letter stay far below the limit of a message. */
        private const val PIECE = 8 * 1024

        /** Null when there is no helper, or when this phone doesn't let it touch. */
        fun open(link: HelperLink): HelperHand? {
            if (link.touchRefused) return null
            val wire = link.connect(Channel.Input) ?: return null
            return try {
                lostOnError {
                    wire.patienceMillis = 2_000
                    wire.receive().expect(Kind.Ready)
                }
                HelperHand(wire)
            } catch (e: BackendException) {
                wire.close()
                HostReport.note("the helper's touch", e)
                if (e.kind == BackendException.Kind.NotAllowed) link.touchRefused = true
                null
            }
        }
    }
}
