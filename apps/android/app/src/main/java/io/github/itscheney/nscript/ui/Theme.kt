// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.ui

import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat

private val accent = Color(0xFF0B6651)
private val accentDark = Color(0xFF86DCC1)
private val onAccentDark = Color(0xFF00382B)

private val light = lightColorScheme(
    primary = accent,
    onPrimary = Color.White,
    primaryContainer = Color(0xFFD5E6DF),
    onPrimaryContainer = Color(0xFF0A4A3B),
    secondaryContainer = Color(0xFFD5E6DF),
    onSecondaryContainer = Color(0xFF0A4A3B),
    background = Color(0xFFEBEFED),
    onBackground = Color(0xFF14201C),
    surface = Color(0xFFEBEFED),
    onSurface = Color(0xFF14201C),
    surfaceVariant = Color(0xFFD3DBD7),
    onSurfaceVariant = Color(0xFF52615B),
    surfaceContainerLowest = Color.White,
    surfaceContainerLow = Color(0xFFEBEFED),
    surfaceContainer = Color.White,
    surfaceContainerHigh = Color.White,
    surfaceContainerHighest = Color.White,
    outline = Color(0xFF6C7B74),
    outlineVariant = Color(0xFFD3DBD7),
    error = Color(0xFFA8321F),
)

private val dark = darkColorScheme(
    primary = accentDark,
    onPrimary = onAccentDark,
    primaryContainer = Color(0xFF24493D),
    onPrimaryContainer = Color(0xFFD6F5EA),
    secondaryContainer = Color(0xFF24493D),
    onSecondaryContainer = Color(0xFFD6F5EA),
    background = Color(0xFF0F1512),
    onBackground = Color(0xFFE3ECE7),
    surface = Color(0xFF0F1512),
    onSurface = Color(0xFFE3ECE7),
    surfaceVariant = Color(0xFF33403A),
    onSurfaceVariant = Color(0xFFA5B3AC),
    surfaceContainerLowest = Color(0xFF0F1512),
    surfaceContainerLow = Color(0xFF151C19),
    surfaceContainer = Color(0xFF1B2420),
    surfaceContainerHigh = Color(0xFF1B2420),
    surfaceContainerHighest = Color(0xFF33403A),
    outline = Color(0xFF6C7B74),
    outlineVariant = Color(0xFF33403A),
    error = Color(0xFFFFB4A6),
)

/** The fixed colours of the design, and status bar icons that can be seen on them. */
@Composable
fun NScriptTheme(isPlaying: Boolean, content: @Composable () -> Unit) {
    val isDark = isSystemInDarkTheme()
    val window = LocalActivity.current?.window
    val view = LocalView.current
    SideEffect {
        if (window != null) {
            val bars = WindowCompat.getInsetsController(window, view)
            // The play screen is always black.
            bars.isAppearanceLightStatusBars = !isDark && !isPlaying
            bars.isAppearanceLightNavigationBars = !isDark && !isPlaying
        }
    }
    MaterialTheme(colorScheme = if (isDark) dark else light, content = content)
}
