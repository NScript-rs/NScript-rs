// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Adjust
import androidx.compose.material.icons.outlined.ArrowDownward
import androidx.compose.material.icons.outlined.JoinFull
import androidx.compose.material.icons.outlined.PlayArrow
import androidx.compose.material.icons.outlined.RadioButtonChecked
import androidx.compose.material.icons.outlined.ViewAgenda
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import io.github.itscheney.nscript.AppViewModel
import io.github.itscheney.nscript.R
import io.github.itscheney.nscript.Screen
import io.github.itscheney.nscript.ui.Page

/** How to play by touch. Shown once before the first game. */
@Composable
fun HelpScreen(model: AppViewModel, screen: Screen.Help) {
    val then = screen.then
    Page(
        title = stringResource(R.string.help_title),
        onBack = model::back,
        bottom = {
            if (then != null) {
                Button(
                    onClick = {
                        model.app.preferences.seenHelp = true
                        model.back()
                        model.start(then, screen.resumes)
                    },
                    modifier = Modifier.navigationBarsPadding().padding(16.dp).fillMaxWidth().heightIn(min = 52.dp),
                ) {
                    Icon(Icons.Outlined.PlayArrow, null, Modifier.padding(end = 8.dp))
                    Text(stringResource(R.string.start_playing))
                }
            }
        },
    ) {
        if (then != null) Text(stringResource(R.string.help_first), color = MaterialTheme.colorScheme.onSurfaceVariant)
        Column {
            Gesture(Icons.Outlined.RadioButtonChecked, R.string.help_tap, R.string.help_tap_text)
            Gesture(Icons.Outlined.Adjust, R.string.help_hold, R.string.help_hold_text)
            Gesture(Icons.Outlined.JoinFull, R.string.help_two, R.string.help_two_text)
            Gesture(Icons.Outlined.ArrowDownward, R.string.help_swipe, R.string.help_swipe_text)
            Gesture(Icons.Outlined.ViewAgenda, R.string.help_choice, R.string.help_choice_text)
        }
    }
}

@Composable
private fun Gesture(icon: ImageVector, title: Int, text: Int) {
    Row(
        Modifier.padding(vertical = 14.dp),
        horizontalArrangement = Arrangement.spacedBy(18.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, null, Modifier.size(48.dp), tint = MaterialTheme.colorScheme.primary)
        Column {
            Text(stringResource(title), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
            Text(stringResource(text), color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
    HorizontalDivider()
}
