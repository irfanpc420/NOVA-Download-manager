package com.nova.downloadmanager

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.nio.file.Files

/**
 * A crafted URL must never escape the app-private destination directory:
 * every sanitized name is a single plain file name, so the file created
 * from it always stays inside its parent directory.
 */
class FileNameSanitizerTest {

    /** The escape proof: the resolved file must stay inside the destination. */
    private fun assertStaysInsideDir(raw: String) {
        val destDir = Files.createTempDirectory("nova-dest").toFile()
        try {
            val name = sanitizeFileName(raw)
            assertFalse("sanitized name must not be empty", name.isEmpty())
            assertFalse("sanitized name must not contain a separator: $name", name.contains('/') || name.contains('\\'))
            val file = File(destDir, name)
            val canonicalDir = destDir.canonicalPath + File.separator
            assertTrue(
                "resolved path ${file.canonicalPath} must stay inside $canonicalDir",
                file.canonicalPath.startsWith(canonicalDir)
            )
        } finally {
            destDir.deleteRecursively()
        }
    }

    @Test
    fun parentTraversalIsNeutralized() {
        assertStaysInsideDir("../../etc/passwd")
        // "/" -> "_", then leading dots are trimmed: ".._.._etc_passwd" -> "_.._etc_passwd".
        assertEquals("_.._etc_passwd", sanitizeFileName("../../etc/passwd"))
    }

    @Test
    fun encodedTraversalIsNeutralized() {
        assertStaysInsideDir("%2E%2E%2Fsecret.txt")
        val name = sanitizeFileName("%2E%2E%2Fsecret.txt")
        assertFalse(name.contains('/'))
        assertFalse(name == "..")
    }

    @Test
    fun encodedSeparatorIsNeutralized() {
        assertEquals("a_b.txt", sanitizeFileName("a%2Fb.txt"))
        assertEquals("a_b.txt", sanitizeFileName("a%5Cb.txt"))
    }

    @Test
    fun backslashIsNeutralized() {
        assertStaysInsideDir("a\\b\\c.txt")
        assertEquals("a_b_c.txt", sanitizeFileName("a\\b\\c.txt"))
    }

    @Test
    fun reservedNamesArePrefixed() {
        assertEquals("_CON", sanitizeFileName("CON"))
        assertEquals("_con.txt", sanitizeFileName("con.txt"))
        assertEquals("_COM1", sanitizeFileName("COM1"))
        assertEquals("_LPT9.doc", sanitizeFileName("LPT9.doc"))
        assertEquals("CONSOLE.txt", sanitizeFileName("CONSOLE.txt"))
    }

    @Test
    fun dotSegmentsBecomeFallback() {
        assertEquals("nova-download", sanitizeFileName("."))
        assertEquals("nova-download", sanitizeFileName(".."))
        assertEquals("nova-download", sanitizeFileName("..."))
        assertStaysInsideDir("..")
    }

    @Test
    fun controlCharsAndNulAreRemoved() {
        val name = sanitizeFileName("a\u0000b\u001Fc.txt")
        assertEquals("a_b_c.txt", name)
        assertTrue(name.none { it.code < 0x20 || it.code == 0x7F })
        assertStaysInsideDir("a%00b.txt")
    }

    @Test
    fun emptyBecomesFallback() {
        assertEquals("nova-download", sanitizeFileName(""))
        assertEquals("nova-download", sanitizeFileName("   "))
    }

    @Test
    fun longNameIsBounded() {
        val name = sanitizeFileName("a".repeat(300) + ".txt")
        assertTrue("name must fit the byte budget", name.toByteArray(Charsets.UTF_8).size <= 200)
        assertFalse("name must not end mid-character", name.endsWith('\uFFFD'))
    }

    @Test
    fun normalNamePassesThrough() {
        assertEquals("report-2026.pdf", sanitizeFileName("report-2026.pdf"))
        assertEquals("my file.zip", sanitizeFileName("my file.zip"))
    }

    @Test
    fun trailingDotsAndSpacesAreStripped() {
        assertEquals("file", sanitizeFileName("file..."))
        assertEquals("file", sanitizeFileName("file.  "))
    }
}
