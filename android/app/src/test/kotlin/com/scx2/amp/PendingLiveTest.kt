package com.scx2.amp

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The merge that keeps a live edit on screen while the amp's reports catch up.
 *
 * Regression: moving a knob in the app sent the frame, but the next incoming
 * live dump still carried the old byte and reverted the control after the old
 * blanket hold expired. Pending bytes now win until the amp echoes them.
 */
class PendingLiveTest {

    private val ampKind = 5
    private val stompKind = 6

    @Test
    fun `an older echo does not pull the edit back`() {
        val incoming = ByteArray(64).also { it[33] = 0x10 }
        val pending = mapOf((ampKind to 33) to 0x63)

        val (merged, confirmed) = mergePendingBytes(ampKind, incoming, pending)

        assertEquals(0x63, merged[33].toInt() and 0xFF)
        assertTrue(confirmed.isEmpty())
    }

    @Test
    fun `the amp's matching value confirms the edit`() {
        val incoming = ByteArray(64).also { it[33] = 0x63 }
        val pending = mapOf((ampKind to 33) to 0x63)

        val (merged, confirmed) = mergePendingBytes(ampKind, incoming, pending)

        assertEquals(0x63, merged[33].toInt() and 0xFF)
        assertEquals(listOf(ampKind to 33), confirmed)
    }

    @Test
    fun `bytes belonging to another block are left alone`() {
        val incoming = ByteArray(64).also { it[33] = 0x10 }
        val pending = mapOf((stompKind to 33) to 0x63)

        val (merged, confirmed) = mergePendingBytes(ampKind, incoming, pending)

        assertEquals(0x10, merged[33].toInt() and 0xFF)
        assertTrue(confirmed.isEmpty())
    }

    @Test
    fun `out of range offsets are ignored`() {
        val incoming = ByteArray(64)
        val pending = mapOf((ampKind to 99) to 0x63)

        val (merged, confirmed) = mergePendingBytes(ampKind, incoming, pending)

        assertArrayEquals(incoming, merged)
        assertTrue(confirmed.isEmpty())
    }

    @Test
    fun `the incoming report is not mutated in place`() {
        val incoming = ByteArray(64).also { it[33] = 0x10 }
        val pending = mapOf((ampKind to 33) to 0x63)

        mergePendingBytes(ampKind, incoming, pending)

        assertEquals(0x10, incoming[33].toInt() and 0xFF)
    }

    @Test
    fun `an entire block payload can be held at once`() {
        val incoming = ByteArray(64) { 0x01 }
        val pending = (16 until 64).associate { (ampKind to it) to 0x42 }

        val (merged, confirmed) = mergePendingBytes(ampKind, incoming, pending)

        for (offset in 16 until 64) {
            assertEquals(0x42, merged[offset].toInt() and 0xFF)
        }
        assertEquals(0x01, merged[15].toInt() and 0xFF)
        assertTrue(confirmed.isEmpty())
    }

    @Test
    fun `voice and selector notices request a live read-back`() {
        assertTrue(noticeRefreshesAmp("state_changed"))
        assertTrue(noticeRefreshesAmp("knob"))
        assertTrue(noticeRefreshesAmp("effect_param"))
        assertFalse(noticeRefreshesAmp("amp_param"))
        assertFalse(noticeRefreshesAmp("ack"))
    }
}
