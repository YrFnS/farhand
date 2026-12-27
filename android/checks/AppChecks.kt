package com.yrfns.farhand.checks.viewer

import com.yrfns.farhand.core.Direction
import com.yrfns.farhand.core.TransferPhase
import com.yrfns.farhand.core.TransferStatus
import com.yrfns.farhand.files.Entry
import com.yrfns.farhand.files.Outgoing
import com.yrfns.farhand.files.TooLarge
import com.yrfns.farhand.files.TransferBook
import com.yrfns.farhand.files.afterStop
import com.yrfns.farhand.files.freeName
import com.yrfns.farhand.files.moving
import com.yrfns.farhand.files.plan
import com.yrfns.farhand.files.publicFolder
import com.yrfns.farhand.files.safeName
import com.yrfns.farhand.lock.LockPolicy
import com.yrfns.farhand.node.NodeNeed
import com.yrfns.farhand.settings.checkCode
import com.yrfns.farhand.settings.checkName
import com.yrfns.farhand.settings.checkNumber
import com.yrfns.farhand.settings.checkRelays
import java.io.File
import java.io.IOException

fun main() {
    check("lock: closed at first, open after a yes, closed after a while away") {
        val lock = LockPolicy()
        holds(!lock.open(0, 60_000), "open without a yes")
        lock.unlocked(1_000)
        holds(lock.open(2_000, 60_000), "closed after a yes")
        lock.left(10_000)
        lock.left(65_000)
        holds(lock.open(69_000, 60_000), "closed too soon")
        lock.left(100_000)
        holds(!lock.open(160_001, 60_000), "open after a minute away")
        holds(!lock.open(160_002, 60_000), "stays closed until the next yes")
    }
    check("lock: connecting asks again unless the yes is recent") {
        val lock = LockPolicy()
        holds(!lock.fresh(0), "fresh without a yes")
        lock.unlocked(1_000)
        holds(lock.fresh(50_000) && !lock.fresh(62_000), "a minute")
    }
    check("node: runs for a reason and tells Android only when it must") {
        holds(!NodeNeed().node && !NodeNeed().service, "nothing to do")
        holds(NodeNeed(visible = true).let { it.node && !it.service }, "a screen shows")
        for (need in listOf(NodeNeed(reachable = true), NodeNeed(sessions = 1), NodeNeed(transfers = 1))) {
            holds(need.node && need.service, "$need")
        }
    }
    check("files: a name can't leave its folder") {
        same("_.._etc_passwd", safeName("/../etc/passwd"))
        same("file", safeName(null))
        same("file", safeName(".."))
        same("file", safeName("  "))
        same("a_b.txt", safeName("a\u0000b.txt"))
        same(".bashrc", safeName(".bashrc"))
        same("صورة.jpg", safeName("صورة.jpg"))
        for (long in listOf("x".repeat(500) + ".jpeg", "ص".repeat(500) + ".jpeg", "😀".repeat(300) + ".jpeg")) {
            val name = safeName(long)
            holds(name.toByteArray().size <= 200 && name.endsWith(".jpeg"), name)
            holds('?' !in String(name.toByteArray()), "half a letter in $name")
        }
    }
    check("files: a second file with one name gets a number") {
        same("a.txt", freeName("a.txt") { false })
        same("a (2).txt", freeName("a.txt") { it == "a.txt" })
        same("a (3)", freeName("a") { it in setOf("a", "a (2)") })
        same(".bashrc (2)", freeName(".bashrc") { it == ".bashrc" })
    }
    check("files: a folder comes with all below it, and nothing leads out of it") {
        val folders = mapOf(
            "top" to listOf(
                Entry("1", "a.txt", false, 5),
                Entry("2", "A.txt", false, null),
                Entry("sub", "../../data", true, null),
                Entry("empty", "empty", true, null),
            ),
            "sub" to listOf(Entry("3", "..", false, 1), Entry("4", "b/c", false, 1)),
            "empty" to emptyList(),
        )
        val files = plan("My: folder", "top", folders::getValue)
        same("My_ folder/a.txt 5, My_ folder/A (2).txt null, My_ folder/.._.._data/file 1, My_ folder/.._.._data/b_c 1",
            files.joinToString { "${it.path} ${it.size}" })
        same("1234", files.joinToString("") { it.id })
        // A folder that says it holds itself.
        val endless = try {
            plan("x", "x") { listOf(Entry("x", "x", true, null)) }
        } catch (_: TooLarge) {
            null
        }
        same(null, endless)
    }
    check("files: what is left of a folder can be sent again after the core stopped") {
        val batch = File("/out/1")
        fun item(name: String, phase: TransferPhase, moving: Boolean = false, copy: File? = File(batch, name), why: String? = null) = TransferBook.Item(
            TransferStatus(7, "tablet", Direction.Sending, name, 5, 1, phase, why), null, copy, moving,
        )
        val items = linkedMapOf(
            1L to item("trip/a", TransferPhase.Done),
            2L to item("trip/day 1/b", TransferPhase.Failed, why = "no room"),
            3L to item("trip/c", TransferPhase.Running),
            4L to item("one.txt", TransferPhase.Running),
            5L to item("in/coming", TransferPhase.Running, copy = null),
            6L to item("here", TransferPhase.Done, moving = true),
            7L to item("full/x", TransferPhase.Failed, why = "no room"),
        )
        val waiting = (8L..9L).associateWith { Outgoing("tablet", File(batch, "trip")) } +
            (10L to Outgoing("pc", File("/out/2/other")))
        val left = afterStop(items, waiting, "stopped")
        same(
            listOf(
                "trip/a Done null /out/1/trip/a tablet",
                "one.txt Failed stopped /out/1/one.txt tablet",
                "in/coming Failed stopped null tablet",
                "here Done null /out/1/here tablet",
                "trip Failed stopped /out/1/trip tablet",
                "full Failed no room /out/1/full tablet",
                "other Failed stopped /out/2/other pc",
            ).joinToString("\n"),
            left.values.joinToString("\n") { "${it.status.name} ${it.status.phase} ${it.status.detail} ${it.source} ${it.status.device}" },
        )
        // The next core gives its own numbers, from one on.
        holds(left.all { (id, item) -> id < 0 && item.status.id == id }, "${left.keys}")
        same("here", left.values.single { it.moving }.status.name)
        same(left.size, afterStop(left, emptyMap(), "stopped").size)
    }
    check("files: whatever goes wrong in a move is undone and becomes one kind of error") {
        for (wrong in listOf(IOException("full"), IllegalStateException("no unique name"), SecurityException())) {
            var undone = false
            val seen = try {
                moving(undo = { undone = true }) { throw wrong }
            } catch (e: IOException) {
                e
            }
            holds(undone, "$wrong isn't undone")
            holds(seen === wrong || seen.cause === wrong, "$wrong is lost")
        }
        val both = try {
            moving(undo = { throw IllegalStateException("gone") }) { throw IOException("full") }
        } catch (e: IOException) {
            e
        }
        same("full", both.message, "the first error counts;")
        var undone = false
        same(5, moving(undo = { undone = true }) { 5 })
        holds(!undone, "undone though all went well")
    }
    check("files: received folders keep their shape below Downloads") {
        same("Download/farhand", publicFolder("/data/in", "/data/in/a.txt"))
        same("Download/farhand/trip/day 1", publicFolder("/data/in/", "/data/in/trip/day 1/a.txt"))
        same(null, publicFolder("/data/in", "/data/inside/a.txt"))
        same(null, publicFolder("/data/in", "/data/in/../node/key"))
        same(null, publicFolder("/data/in", "/data/in//a.txt"))
    }
    check("settings: what can be typed") {
        same("My phone", checkName("  My phone "))
        same(47800, checkNumber("47800", 1024..65535))
        same(47800, checkNumber("٤٧٨٠٠", 1024..65535))
        same(null, checkNumber("80", 1024..65535))
        same(null, checkNumber("4e4", 1024..65535))
        same(null, checkName(" "))
        same(null, checkName("x".repeat(65)))
        same(null, checkNumber("99999999999", 0..Int.MAX_VALUE))
        same(5, checkNumber(" 5 ", 1..8))
        same("12345678", checkCode("1234 5678"))
        same("12345678", checkCode("١٢٣٤-٥٦٧٨"))
        same(null, checkCode("1234567"))
        same(listOf("https://relay.example.com", "https://a.example:8443"), checkRelays(" https://relay.example.com\n\nhttps://a.example:8443"))
        same(null, checkRelays("ftp://relay.example.com"))
        same(null, checkRelays("https://user@relay.example.com"))
        same(null, checkRelays(""))
    }
    finish()
}
