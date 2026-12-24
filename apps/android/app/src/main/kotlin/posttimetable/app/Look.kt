package posttimetable.app

import android.app.Activity
import androidx.compose.foundation.text.selection.LocalTextSelectionColors
import androidx.compose.foundation.text.selection.TextSelectionColors
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.lightColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import posttimetable.core.Platform

/** mark: today. new: the New post button. go: main buttons. */
@Immutable
class Colors(
    val id: String, val name: String, val dark: Boolean, val ink: Color, val ink2: Color, val ground: Color, val paper: Color, val soft: Color, val soft2: Color, val line: Color, val edge: Color,
    val rail: Color, val railLine: Color, val mark: Color, val markInk: Color, val mark2: Color, val new: Color, val go: Color, val goInk: Color, val bad: Color, val bad2: Color, val good: Color,
) {
    /** For small dots, where the badge color would be too dark at night. */
    fun dot(p: Platform) = if (dark && p == Platform.X) ink else of(p)
    fun of(p: Platform) = when (p) { Platform.YouTube -> Color(0xFFC93C37); Platform.Instagram -> Color(0xFFAD4A8B); Platform.Facebook -> Color(0xFF3F6CB8); Platform.X -> if (dark) Color(0xFF0B0E0D) else Color(0xFF26292B) }
}

private fun c(hex: Long) = Color(0xFF000000 or hex)
val themes = listOf(
    Colors("blossom", "Blossom", false, c(0x2d3a35), c(0x5b6b64), c(0xe6ede2), c(0xffffff), c(0xf0f5ed), c(0xe2ebde), c(0xdce5d8), c(0x9fb2a4), c(0xc9dac2), c(0x9db594), c(0xf6c0cc), c(0x3d2229), c(0xfde8ec), c(0xf2a9b9), c(0x35604f), c(0xffffff), c(0xb3261e), c(0xfbe6e3), c(0x2c7450)),
    Colors("lagoon", "Lagoon", false, c(0x1f3347), c(0x51667a), c(0xdfebf1), c(0xffffff), c(0xedf5f9), c(0xdbe9f0), c(0xd3e1e9), c(0x92abbc), c(0xb5d9e4), c(0x83b3c2), c(0xffd59b), c(0x402a0c), c(0xfff1dc), c(0xffc27c), c(0x1f5f7a), c(0xffffff), c(0xb3261e), c(0xfbe6e3), c(0x1f7355)),
    Colors("night", "Night", true, c(0xe9efea), c(0xa6b5ad), c(0x151c1a), c(0x1f2826), c(0x2a3532), c(0x35423e), c(0x33403c), c(0x5d7068), c(0x2b3f38), c(0x4b655b), c(0xf2a9b9), c(0x33191f), c(0x4b343b), c(0xf2a9b9), c(0xa9cfba), c(0x15211b), c(0xff9d92), c(0x4a2b28), c(0x8fd3ab)),
)

val LocalColors = staticCompositionLocalOf { themes[0] }
val colors @Composable get() = LocalColors.current
val barlow = FontFamily(Font(R.font.barlow_regular), Font(R.font.barlow_medium, FontWeight.Medium), Font(R.font.barlow_semibold, FontWeight.SemiBold), Font(R.font.barlow_bold, FontWeight.Bold))

@Composable
fun Look(theme: String, content: @Composable () -> Unit) {
    val k = themes.find { it.id == theme } ?: themes[0]
    val scheme = (if (k.dark) darkColorScheme() else lightColorScheme()).copy(
        primary = k.go, onPrimary = k.goInk, primaryContainer = k.soft2, onPrimaryContainer = k.ink, secondary = k.go, onSecondary = k.goInk, secondaryContainer = k.soft2, onSecondaryContainer = k.ink,
        tertiary = k.mark, onTertiary = k.markInk, tertiaryContainer = k.mark, onTertiaryContainer = k.markInk,
        background = k.ground, onBackground = k.ink, surface = k.paper, onSurface = k.ink, surfaceVariant = k.soft2, onSurfaceVariant = k.ink2, surfaceTint = k.paper,
        surfaceContainerLowest = k.paper, surfaceContainerLow = k.paper, surfaceContainer = k.paper, surfaceContainerHigh = k.paper, surfaceContainerHighest = k.soft2, outline = k.edge, outlineVariant = k.line, error = k.bad, errorContainer = k.bad2, onErrorContainer = k.ink)
    val plain = Typography()
    fun TextStyle.ours() = copy(fontFamily = barlow)
    val type = with(plain) { Typography(displayLarge.ours(), displayMedium.ours(), displaySmall.ours(), headlineLarge.ours(), headlineMedium.ours(), headlineSmall.ours(), titleLarge.ours(), titleMedium.ours(), titleSmall.ours(), bodyLarge.ours(), bodyMedium.ours(), bodySmall.ours(), labelLarge.ours(), labelMedium.ours(), labelSmall.ours()) }
    val view = LocalView.current
    if (!view.isInEditMode) SideEffect { (view.context as? Activity)?.window?.let { w -> WindowCompat.getInsetsController(w, view).apply { isAppearanceLightStatusBars = !k.dark; isAppearanceLightNavigationBars = !k.dark } } }
    MaterialTheme(scheme, typography = type) {
        CompositionLocalProvider(LocalColors provides k, LocalContentColor provides k.ink, LocalTextStyle provides TextStyle(fontFamily = barlow, fontSize = 16.sp, lineHeight = 22.sp), LocalTextSelectionColors provides TextSelectionColors(k.go, k.go.copy(alpha = .3f)), content = content)
    }
}
