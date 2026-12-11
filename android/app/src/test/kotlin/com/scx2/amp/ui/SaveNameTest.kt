package com.scx2.amp.ui

import com.scx2.amp.PresetUi
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * The name offered by "Save live": an occupied slot keeps the name it already
 * has until the person types a new one.
 */
class SaveNameTest {

    private val presets = listOf(
        PresetUi(bank = 1, index = 1, name = "Clean"),
        PresetUi(bank = 1, index = 2, name = "Crunch"),
        PresetUi(bank = 2, index = 1, name = "Delay"),
        PresetUi(bank = 2, index = 2, name = "   "),
    )

    @Test
    fun `an occupied slot keeps its stored name`() {
        assertEquals("Clean", saveNameFor(presets, 1, 1, "My preset"))
    }

    @Test
    fun `the bank is part of the slot lookup`() {
        assertEquals("Delay", saveNameFor(presets, 2, 1, "My preset"))
    }

    @Test
    fun `an empty slot falls back to the live name`() {
        assertEquals("My preset", saveNameFor(presets, 1, 3, "My preset"))
        assertEquals("My preset", saveNameFor(presets, 2, 2, "My preset"))
    }
}
