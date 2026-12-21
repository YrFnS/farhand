package com.yrfns.farhand.files

/**
 * A file name to use in our own folder. It comes from another app, so it may hold a path, be
 * empty or be far too long.
 */
fun safeName(name: String?): String {
    val clean = name.orEmpty().map { if (it in "/\\:*?\"<>|" || it.isISOControl()) '_' else it }
        .joinToString("").trim().trimEnd('.')
    if (clean.isEmpty() || clean.all { it == '.' || it == '_' }) return "file"
    if (clean.toByteArray().size <= MOST_BYTES) return clean
    val ending = clean.substringAfterLast('.', "").takeIf { it.length in 1..10 }?.let { ".$it" }.orEmpty()
    var stem = clean.removeSuffix(ending)
    while ((stem + ending).toByteArray().size > MOST_BYTES) stem = stem.dropLast(1)
    return stem.dropLastWhile { it.isHighSurrogate() } + ending
}

/** The same name, or one with a number when it is taken. */
fun freeName(name: String, taken: (String) -> Boolean): String {
    if (!taken(name)) return name
    val dot = name.lastIndexOf('.').takeIf { it > 0 } ?: name.length
    return generateSequence(2) { it + 1 }
        .map { "${name.substring(0, dot)} ($it)${name.substring(dot)}" }
        .first { !taken(it) }
}

/**
 * The folder below Downloads for a received file, or null when the file isn't inside `root`.
 * Both are whole paths, as the core gave them.
 */
fun publicFolder(root: String, file: String): String? {
    val base = root.trimEnd('/') + "/"
    if (!file.startsWith(base)) return null
    val parts = file.removePrefix(base).split('/').dropLast(1)
    if (parts.any { it == ".." || it == "." || it.isEmpty() }) return null
    return (listOf("Download", "farhand") + parts).joinToString("/")
}

/** The most that Android's file systems take is 255. */
private const val MOST_BYTES = 200
