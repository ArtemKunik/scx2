package com.scx2.amp.ui

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.scx2.amp.R

/**
 * The desktop editor's palette, lifted to graphite for the phone.
 *
 * The hierarchy is the same — stage, rails, raised panels, one amber action,
 * red for errors — but the near-black desktop stage is too heavy on a small
 * screen in daylight, so the mobile ramp starts at graphite and the hairlines
 * and secondary text are brighter to keep the same contrast.
 */
object Scx2 {
    val Stage = Color(0xFF15151A)
    val Rail = Color(0xFF1C1C22)
    val Raised = Color(0xFF232329)
    val Hairline = Color(0xFF34343D)
    val HairlineSoft = Color(0xFF2A2A31)
    val Text = Color(0xFFF6F3EC)
    val TextSecondary = Color(0xFFB4B0A7)
    val TextTertiary = Color(0xFF827D74)
    val Amber = Color(0xFFFFB347)
    val Red = Color(0xFFFF6B5E)
    /** The desktop tuner's in-tune green, the one exception to amber. */
    val InTune = Color(0xFF7ECF8F)
    val InTuneDim = Color(0xFF203428)
    /** Oxblood grille cloth, the one place the amp's era shows. */
    val Grille = Color(0xFF1B0E0C)
    val GrilleDark = Color(0xFF120807)
}

/** IBM Plex Sans, bundled with the app like the desktop build. */
val PlexSans = FontFamily(
    Font(R.font.ibm_plex_sans_regular, FontWeight.Normal),
    Font(R.font.ibm_plex_sans_medium, FontWeight.Medium),
    Font(R.font.ibm_plex_sans_semibold, FontWeight.SemiBold),
)

/** Every number that comes from the amp is mono. */
val PlexMono = FontFamily(
    Font(R.font.ibm_plex_mono_regular, FontWeight.Normal),
    Font(R.font.ibm_plex_mono_medium, FontWeight.Medium),
)

private val Colors = darkColorScheme(
    primary = Scx2.Amber,
    onPrimary = Scx2.Stage,
    secondary = Scx2.TextSecondary,
    onSecondary = Scx2.Stage,
    background = Scx2.Stage,
    onBackground = Scx2.Text,
    surface = Scx2.Raised,
    onSurface = Scx2.Text,
    surfaceVariant = Scx2.Rail,
    onSurfaceVariant = Scx2.TextSecondary,
    outline = Scx2.Hairline,
    error = Scx2.Red,
    onError = Scx2.Stage,
)

// A front panel is silkscreened in tracked caps; sizes and tracking come from
// docs/design.md.
private val Type = Typography(
    displayLarge = TextStyle(
        fontFamily = PlexSans,
        fontWeight = FontWeight.SemiBold,
        fontSize = 84.sp,
        letterSpacing = (-1.5).sp,
        color = Scx2.Text,
    ),
    headlineMedium = TextStyle(
        fontFamily = PlexSans,
        fontWeight = FontWeight.SemiBold,
        fontSize = 28.sp,
        color = Scx2.Text,
    ),
    titleLarge = TextStyle(
        fontFamily = PlexSans,
        fontWeight = FontWeight.SemiBold,
        fontSize = 22.sp,
        color = Scx2.Text,
    ),
    titleMedium = TextStyle(
        fontFamily = PlexSans,
        fontWeight = FontWeight.Medium,
        fontSize = 16.sp,
        color = Scx2.Text,
    ),
    bodyLarge = TextStyle(fontFamily = PlexSans, fontSize = 15.sp, color = Scx2.Text),
    bodyMedium = TextStyle(fontFamily = PlexSans, fontSize = 13.5.sp, color = Scx2.Text),
    bodySmall = TextStyle(fontFamily = PlexSans, fontSize = 12.sp, color = Scx2.TextSecondary),
    labelLarge = TextStyle(
        fontFamily = PlexSans,
        fontWeight = FontWeight.Medium,
        fontSize = 11.sp,
        letterSpacing = 1.3.sp,
        color = Scx2.TextSecondary,
    ),
    labelMedium = TextStyle(
        fontFamily = PlexSans,
        fontWeight = FontWeight.Medium,
        fontSize = 9.sp,
        letterSpacing = 1.5.sp,
        color = Scx2.TextTertiary,
    ),
    labelSmall = TextStyle(
        fontFamily = PlexSans,
        fontWeight = FontWeight.Medium,
        fontSize = 8.sp,
        letterSpacing = 1.7.sp,
        color = Scx2.TextTertiary,
    ),
)

private val Square = Shapes(
    extraSmall = RoundedCornerShape(0.dp),
    small = RoundedCornerShape(0.dp),
    medium = RoundedCornerShape(0.dp),
    large = RoundedCornerShape(0.dp),
    extraLarge = RoundedCornerShape(0.dp),
)

@Composable
fun Scx2Theme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = Colors,
        typography = Type,
        shapes = Square,
        content = content,
    )
}
