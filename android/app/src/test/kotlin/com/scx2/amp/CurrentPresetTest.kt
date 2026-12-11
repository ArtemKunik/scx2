package com.scx2.amp

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The live buffer is matched back to stored Voice/FX slots by payload, because
 * the SCX2 does not report the front-panel detent in a usable form.
 */
class CurrentPresetTest {

    private fun block(kind: Int, model: Int, vararg params: Int): ByteArray {
        val raw = ByteArray(64)
        raw[0] = 0x1C
        raw[1] = kind.toByte()
        raw[2] = 0x01
        raw[16] = (model and 0xFF).toByte()
        raw[17] = ((model shr 8) and 0xFF).toByte()
        params.forEachIndexed { index, value -> raw[32 + index] = value.toByte() }
        return raw
    }

    private fun slot(bank: Int, index: Int, name: String, vararg blocks: Pair<Int, ByteArray>) =
        StoredSlot(bank, index, name, blocks.toMap())

    @Test
    fun `a voice slot matches on the amp and stomp payloads only`() {
        val live = mapOf(
            5 to block(5, 0x0053, 0x10, 0x20),
            6 to block(6, 0x0010, 0x30),
            7 to block(7, 0x000b, 0x40),
        )
        val voice = slot(
            bank = 1,
            index = 2,
            name = "Tweed",
            blocks = arrayOf(
                5 to block(5, 0x0053, 0x10, 0x20),
                6 to block(6, 0x0010, 0x30),
            ),
        )

        assertEquals(listOf(voice), matchingSlots(live, listOf(voice), bank = 1))
    }

    @Test
    fun `the report header does not take part in the match`() {
        val storedAmp = block(5, 0x0053, 0x10).also {
            it[3] = 1
            it[4] = 7
            it[5] = 0x55
        }
        val liveAmp = block(5, 0x0053, 0x10).also {
            it[3] = 0
            it[4] = 0
            it[5] = 0
        }
        val voice = slot(1, 7, "Twin", blocks = arrayOf(5 to storedAmp))

        assertEquals(
            listOf(voice),
            matchingSlots(mapOf(5 to liveAmp), listOf(voice), bank = 1),
        )
    }

    @Test
    fun `a changed amp parameter no longer matches the voice slot`() {
        val live = mapOf(
            5 to block(5, 0x0053, 0x10, 0x21),
            6 to block(6, 0x0010, 0x30),
        )
        val voice = slot(
            1,
            2,
            "Tweed",
            blocks = arrayOf(
                5 to block(5, 0x0053, 0x10, 0x20),
                6 to block(6, 0x0010, 0x30),
            ),
        )

        assertTrue(matchingSlots(live, listOf(voice), bank = 1).isEmpty())
    }

    @Test
    fun `turning the cabinet off no longer matches the voice slot`() {
        val storedAmp = block(5, 0x0053, 0x10).also { it[49] = 5 }
        val liveAmp = block(5, 0x0053, 0x10).also { it[49] = 0 }
        val voice = slot(1, 6, "'65 Deluxe", blocks = arrayOf(5 to storedAmp))

        assertTrue(matchingSlots(mapOf(5 to liveAmp), listOf(voice), bank = 1).isEmpty())
    }

    @Test
    fun `a cabinet-only edit still finds the voice slot being edited`() {
        val storedAmp = block(5, 0x0053, 0x10).also { it[49] = 5 }
        val liveAmp = block(5, 0x0053, 0x10).also { it[49] = 0 }
        val voice = slot(1, 6, "'65 Deluxe", blocks = arrayOf(5 to storedAmp))

        val matches = matchingSlots(mapOf(5 to liveAmp), listOf(voice), bank = 1) { kind, offset ->
            kind == 5 && offset == 49
        }

        assertEquals(listOf(voice), matches)
    }

    @Test
    fun `ignoring the cabinet does not ignore a stomp byte at the same offset`() {
        val storedAmp = block(5, 0x0053, 0x10).also { it[49] = 5 }
        val liveAmp = block(5, 0x0053, 0x10).also { it[49] = 5 }
        val storedStomp = block(6, 0x0007, 0x30).also { it[49] = 1 }
        val liveStomp = block(6, 0x0007, 0x30).also { it[49] = 2 }
        val voice = slot(
            1,
            6,
            "'65 Deluxe",
            blocks = arrayOf(5 to storedAmp, 6 to storedStomp),
        )

        val matches = matchingSlots(
            mapOf(5 to liveAmp, 6 to liveStomp),
            listOf(voice),
            bank = 1,
        ) { kind, offset -> kind == 5 && offset == 49 }

        assertTrue(matches.isEmpty())
    }

    @Test
    fun `an FX slot matches on modulation delay and reverb only`() {
        val live = mapOf(
            5 to block(5, 0x0067, 0x01),
            7 to block(7, 0x003b, 0x50),
            8 to block(8, 0x0016, 0x60),
            9 to block(9, 0x0024, 0x70),
        )
        val fx = slot(
            bank = 2,
            index = 4,
            name = "Wash",
            blocks = arrayOf(
                7 to block(7, 0x003b, 0x50),
                8 to block(8, 0x0016, 0x60),
                9 to block(9, 0x0024, 0x70),
            ),
        )

        assertEquals(listOf(fx), matchingSlots(live, listOf(fx), bank = 2))
    }

    @Test
    fun `a block the stored slot does not carry is ignored`() {
        val live = mapOf(
            5 to block(5, 0x00eb),
            6 to block(6, 0x0009, 0x22),
        )
        val clean = slot(1, 16, "Clean Channel", blocks = arrayOf(5 to block(5, 0x00eb)))

        assertEquals(listOf(clean), matchingSlots(live, listOf(clean), bank = 1))
    }

    @Test
    fun `the two banks do not match each other's slots`() {
        val live = mapOf(5 to block(5, 0x0053, 0x10))
        val ampSlot = slot(1, 1, "Amp", blocks = arrayOf(5 to block(5, 0x0053, 0x10)))
        val fxSlot = slot(2, 1, "FX", blocks = arrayOf(7 to block(7, 0x000b)))

        assertEquals(listOf(ampSlot), matchingSlots(live, listOf(ampSlot, fxSlot), bank = 1))
        assertTrue(matchingSlots(live, listOf(ampSlot, fxSlot), bank = 2).isEmpty())
    }
}
