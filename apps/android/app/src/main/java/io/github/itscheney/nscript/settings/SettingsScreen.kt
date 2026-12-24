// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.itscheney.nscript.AppViewModel
import io.github.itscheney.nscript.BuildConfig
import io.github.itscheney.nscript.R
import io.github.itscheney.nscript.Screen
import io.github.itscheney.nscript.play.ButtonSide
import io.github.itscheney.nscript.ui.Card
import io.github.itscheney.nscript.ui.CardRow
import io.github.itscheney.nscript.ui.Page
import io.github.itscheney.nscript.ui.SectionTitle

private val encodings = listOf(null, "Shift-JIS", "GBK", "UTF-8")

/** The settings of all games. Opened from a game they also have what is only its own. */
@Composable
fun SettingsScreen(model: AppViewModel, id: String?) {
    val preferences = model.app.preferences
    val game = id?.let(model::game)
    val title = if (game == null) {
        stringResource(R.string.settings)
    } else {
        stringResource(R.string.settings_for, game.title)
    }
    Page(title = title, onBack = model::back) {
        Section(stringResource(R.string.section_text)) {
            Card {
                Row(
                    Modifier
                        .fillMaxWidth()
                        .toggleable(preferences.showText, role = Role.Switch) { preferences.showText = it }
                        .padding(16.dp, 10.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(stringResource(R.string.show_text), Modifier.weight(1f), fontWeight = FontWeight.Medium)
                    Switch(preferences.showText, onCheckedChange = null)
                }
                val sizeLabel = stringResource(R.string.text_size)
                Row(
                    Modifier.padding(horizontal = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(stringResource(R.string.text_sample), fontSize = 14.sp)
                    Slider(
                        value = preferences.textSize.toFloat(),
                        onValueChange = { preferences.textSize = it.toInt() },
                        valueRange = 15f..30f,
                        modifier = Modifier.weight(1f).semantics { contentDescription = sizeLabel },
                        enabled = preferences.showText,
                    )
                    Text(stringResource(R.string.text_sample), fontSize = 26.sp)
                }
            }
        }
        Section(stringResource(R.string.section_picture)) {
            Choice(
                listOf(true to stringResource(R.string.smooth), false to stringResource(R.string.sharp)),
                preferences.smooth,
            ) { preferences.smooth = it }
        }
        Section(stringResource(R.string.section_skip)) {
            Choice(
                listOf(
                    SkipMode.AsGame to stringResource(R.string.skip_game),
                    SkipMode.AllText to stringResource(R.string.skip_all),
                    SkipMode.ReadText to stringResource(R.string.skip_read),
                ),
                preferences.skip,
            ) { preferences.skip = it }
        }
        Section(stringResource(R.string.section_side)) {
            Choice(
                listOf(
                    ButtonSide.Both to stringResource(R.string.side_both),
                    ButtonSide.Left to stringResource(R.string.side_left),
                    ButtonSide.Right to stringResource(R.string.side_right),
                ),
                preferences.side,
            ) { preferences.side = it }
        }
        if (id != null) {
            Section(stringResource(R.string.section_wrong)) { Encoding(model, id) }
        } else {
            Section(stringResource(R.string.section_help)) {
                Card {
                    CardRow(stringResource(R.string.touch_help), onClick = { model.show(Screen.Help(null)) })
                }
            }
            About(model)
        }
    }
}

@Composable
private fun Section(title: String, content: @Composable () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        SectionTitle(title)
        content()
    }
}

/** Buttons side by side, of which one is chosen. */
@Composable
private fun <T> Choice(options: List<Pair<T, String>>, chosen: T, onChoose: (T) -> Unit) {
    Card {
        Row(
            Modifier.padding(12.dp, 8.dp).height(IntrinsicSize.Min).selectableGroup(),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            for ((value, label) in options) {
                val isChosen = value == chosen
                Surface(
                    color = if (isChosen) MaterialTheme.colorScheme.primary else Color.Transparent,
                    contentColor = if (isChosen) {
                        MaterialTheme.colorScheme.onPrimary
                    } else {
                        MaterialTheme.colorScheme.onSurface
                    },
                    shape = RoundedCornerShape(9.dp),
                    modifier = Modifier.weight(1f).fillMaxHeight(),
                ) {
                    Box(
                        Modifier
                            .selectable(isChosen, role = Role.RadioButton) { onChoose(value) }
                            .heightIn(min = 48.dp)
                            .padding(6.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            label,
                            textAlign = TextAlign.Center,
                            style = MaterialTheme.typography.bodyMedium,
                            fontWeight = if (isChosen) FontWeight.Bold else FontWeight.Medium,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun Encoding(model: AppViewModel, id: String) {
    val preferences = model.app.preferences
    val chosen = preferences.encoding(id)
    val found = model.game(id)?.info?.encoding
    var isChoosing by remember { mutableStateOf(false) }
    val automatic = if (found == null) {
        stringResource(R.string.encoding_automatic)
    } else {
        stringResource(R.string.encoding_automatic_found, found)
    }
    Card {
        CardRow(stringResource(R.string.encoding), value = chosen ?: automatic, onClick = { isChoosing = true })
    }
    if (isChoosing) {
        AlertDialog(
            onDismissRequest = { isChoosing = false },
            title = { Text(stringResource(R.string.encoding)) },
            text = {
                Column(Modifier.selectableGroup()) {
                    for (encoding in encodings) {
                        Row(
                            Modifier
                                .fillMaxWidth()
                                .selectable(encoding == chosen, role = Role.RadioButton) {
                                    preferences.setEncoding(id, encoding)
                                    isChoosing = false
                                }
                                .heightIn(min = 48.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            RadioButton(encoding == chosen, onClick = null)
                            Text(encoding ?: automatic)
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { isChoosing = false }) { Text(stringResource(R.string.cancel)) }
            },
        )
    }
}

@Composable
private fun About(model: AppViewModel) {
    val links = LocalUriHandler.current
    val source = stringResource(R.string.source_url)
    Section(stringResource(R.string.section_about)) {
        Card {
            CardRow(stringResource(R.string.version), value = BuildConfig.VERSION_NAME)
            CardRow(stringResource(R.string.license), value = stringResource(R.string.license_name))
            // A phone without a browser cannot open links; the address can still be read.
            CardRow(stringResource(R.string.source), text = source, onClick = { runCatching { links.openUri(source) } })
            CardRow(
                stringResource(R.string.font_licences),
                text = stringResource(R.string.about_fonts),
                onClick = { model.show(Screen.Licences) },
            )
        }
    }
}
