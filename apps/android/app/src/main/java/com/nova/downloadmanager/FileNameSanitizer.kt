package com.nova.downloadmanager

import java.net.URLDecoder

/**
 * Turns an untrusted filename (a URL path segment, a stored download title)
 * into a single safe file name inside the app-private destination directory.
 *
 * Threats handled:
 * - Decoded separators (`%2F`, `%5C`) and raw `/` / `\` that would escape
 *   the destination directory or create subdirectories.
 * - Dot segments (`.`, `..`) that are directory references, not file names.
 * - Control characters and NUL bytes (`%00`), which are illegal in file
 *   names and can truncate names in native code.
 * - Windows-reserved names (CON, PRN, AUX, NUL, COM1–9, LPT1–9, with or
 *   without an extension), rejected by some filesystems and by
 *   DownloadManager on some devices.
 * - Trailing dots/spaces, which Windows strips (so `file.` and `file` would
 *   collide), and names longer than the 255-byte filesystem limit.
 *
 * The result is always a non-empty plain file name with no separator: the
 * file created from it can never escape its parent directory.
 */
private val RESERVED_NAMES: Set<String> = setOf("CON", "PRN", "AUX", "NUL") +
    (1..9).flatMap { listOf("COM$it", "LPT$it") }

/** Byte budget for the name, under the 255-byte ext4 limit. */
private const val MAX_NAME_BYTES = 200

fun sanitizeFileName(raw: String): String {
    // Decode percent-encoding first: %2F must not survive as a separator,
    // and %00 must not survive as a NUL byte.
    var name = try {
        URLDecoder.decode(raw, "UTF-8")
    } catch (_: Exception) {
        raw
    }
    // Anything that is not a plain file-name character becomes an underscore.
    val cleaned = StringBuilder(name.length)
    for (ch in name) {
        val code = ch.code
        if (ch == '/' || ch == '\\' || code < 0x20 || code == 0x7F) {
            cleaned.append('_')
        } else {
            cleaned.append(ch)
        }
    }
    // Trailing dots/spaces are stripped by Windows; leading dots make hidden
    // files and hide the real name.
    name = cleaned.toString().trim().trim('.', ' ')
    // Dot segments must never survive: "." and ".." are directory references.
    if (name.isEmpty() || name == "." || name == "..") return "nova-download"
    // Windows-reserved names (with or without an extension) are prefixed.
    val stem = name.substringBefore('.').uppercase()
    if (stem in RESERVED_NAMES) name = "_$name"
    // Bound the byte length (ext4 allows 255 bytes per name). Cutting a
    // multi-byte UTF-8 sequence leaves a U+FFFD replacement character at the
    // end; drop it so the name never ends mid-character.
    val bytes = name.toByteArray(Charsets.UTF_8)
    if (bytes.size > MAX_NAME_BYTES) {
        name = String(bytes, 0, MAX_NAME_BYTES, Charsets.UTF_8).trimEnd('\uFFFD')
    }
    return name.ifEmpty { "nova-download" }
}
