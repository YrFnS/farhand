package com.yrfns.farhand.files

/** What is in a folder, as the app that has it lists it. */
class Entry(val id: String, val name: String?, val folder: Boolean, val size: Long?)

/** A file to copy, and where it goes below our own folder. */
class Planned(val id: String, val path: String, val size: Long?)

/** More files than a hand meant to send, or folders in folders without an end. */
class TooLarge : Exception()

/**
 * All files in a folder and in the folders below it. Their names come from another app, so none
 * of them can lead out of the folder, and two of one name both stay.
 */
fun plan(name: String?, id: String, list: (String) -> List<Entry>): List<Planned> {
    val files = ArrayList<Planned>()
    fun walk(id: String, path: String, depth: Int) {
        if (depth > MOST_DEEP) throw TooLarge()
        val names = HashSet<String>()
        for (entry in list(id)) {
            // Systems without capitals would make one file of two.
            val own = freeName(safeName(entry.name)) { it.lowercase() in names }
            names += own.lowercase()
            if (entry.folder) walk(entry.id, "$path/$own", depth + 1) else files += Planned(entry.id, "$path/$own", entry.size)
            if (files.size > MOST_FILES) throw TooLarge()
        }
    }
    walk(id, safeName(name), 1)
    return files
}

/** The other device takes no more than 64. */
private const val MOST_DEEP = 60
private const val MOST_FILES = 10_000
