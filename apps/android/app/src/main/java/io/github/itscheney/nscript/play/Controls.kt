// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.play

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Article
import androidx.compose.material.icons.automirrored.outlined.Notes
import androidx.compose.material.icons.automirrored.outlined.PlaylistPlay
import androidx.compose.material.icons.outlined.FastForward
import androidx.compose.material.icons.outlined.GridView
import androidx.compose.material.icons.outlined.VisibilityOff
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.itscheney.nscript.R

/** The play screen is black whatever the theme of the system is. */
val PlayText = Color(0xFFE6ECE9)
val PlayControl = Color(0xFFCDD7D2)
val PlayAccent = Color(0xFF86DCC1)
val PlayOnAccent = Color(0xFF00382B)
val PlayLine = Color(0xFF26302C)

/** One button with its word. Auto and Skip show whether they are on. */
@Composable
fun ControlButton(control: Control, isOn: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val icon = when (control) {
        Control.Games -> Icons.Outlined.GridView
        Control.Menu -> Icons.AutoMirrored.Outlined.Article
        Control.Auto -> Icons.AutoMirrored.Outlined.PlaylistPlay
        Control.Skip -> Icons.Outlined.FastForward
        Control.Older -> Icons.AutoMirrored.Outlined.Notes
        Control.Hide -> Icons.Outlined.VisibilityOff
    }
    val label = stringResource(
        when (control) {
            Control.Games -> R.string.control_games
            Control.Menu -> R.string.control_menu
            Control.Auto -> R.string.control_auto
            Control.Skip -> R.string.control_skip
            Control.Older -> R.string.control_older
            Control.Hide -> R.string.control_hide
        },
    )
    val isToggle = control == Control.Auto || control == Control.Skip
    val color = if (isOn) PlayOnAccent else PlayControl
    Column(
        modifier
            .clip(RoundedCornerShape(12.dp))
            .background(if (isOn) PlayAccent else Color.Transparent)
            .then(
                if (isToggle) {
                    Modifier.toggleable(value = isOn, role = Role.Button) { onClick() }
                } else {
                    Modifier.clickable(role = Role.Button, onClick = onClick)
                },
            )
            .heightIn(min = 62.dp)
            .padding(horizontal = 2.dp, vertical = 6.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterVertically),
    ) {
        Icon(icon, null, tint = color)
        Text(
            label,
            color = color,
            fontSize = 12.sp,
            lineHeight = 14.sp,
            fontWeight = FontWeight.Medium,
            textAlign = TextAlign.Center,
            maxLines = 2,
        )
    }
}
