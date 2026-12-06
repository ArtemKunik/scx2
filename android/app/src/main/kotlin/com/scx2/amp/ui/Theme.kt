package com.scx2.amp.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

private val Tweed = Color(0xFFD9A05B)
private val Amber = Color(0xFFFFB74D)
private val Charcoal = Color(0xFF141210)
private val Panel = Color(0xFF1E1B18)

private val DarkColors = darkColorScheme(
    primary = Amber,
    onPrimary = Color(0xFF2A1A00),
    secondary = Tweed,
    background = Charcoal,
    surface = Panel,
    surfaceVariant = Color(0xFF2A2521),
    onBackground = Color(0xFFF1E6D8),
    onSurface = Color(0xFFF1E6D8),
)

private val LightColors = lightColorScheme(
    primary = Color(0xFF8A5A12),
    secondary = Color(0xFF7A5420),
    background = Color(0xFFFAF3E8),
    surface = Color(0xFFFFFBF4),
)

@Composable
fun Scx2Theme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = if (isSystemInDarkTheme()) DarkColors else LightColors,
        content = content,
    )
}
