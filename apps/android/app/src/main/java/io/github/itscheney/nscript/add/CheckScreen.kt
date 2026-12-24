// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.add

import android.text.format.Formatter
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material.icons.outlined.PlayArrow
import androidx.compose.material.icons.outlined.Warning
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import io.github.itscheney.nscript.AppViewModel
import io.github.itscheney.nscript.R
import io.github.itscheney.nscript.ui.Card
import io.github.itscheney.nscript.ui.CardRow
import io.github.itscheney.nscript.ui.Page

/** What was found in a game that just came. */
@Composable
fun CheckScreen(model: AppViewModel, id: String) {
    // The list may still be on its way.
    val game = model.game(id) ?: return
    val context = LocalContext.current
    Page(
        title = stringResource(R.string.add_game),
        onBack = model::back,
        bottom = {
            Column(Modifier.navigationBarsPadding().padding(16.dp)) {
                Button(
                    onClick = { model.play(id, resumes = false) },
                    enabled = game.error == null,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp),
                ) {
                    Icon(Icons.Outlined.PlayArrow, null, Modifier.padding(end = 8.dp))
                    Text(stringResource(R.string.play))
                }
                TextButton(onClick = model::back, Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                    Text(stringResource(R.string.later))
                }
            }
        },
    ) {
        Column {
            Text(game.title, style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.Black)
            val error = game.error
            if (error == null) {
                Text(stringResource(R.string.can_be_played), color = MaterialTheme.colorScheme.onSurfaceVariant)
            } else {
                Text(error, color = MaterialTheme.colorScheme.error)
            }
        }
        val info = game.info ?: return@Page
        val good = Icons.Outlined.Check
        Card {
            CardRow(stringResource(R.string.check_script), good, value = info.encoding)
            CardRow(
                stringResource(R.string.check_picture),
                good,
                value = stringResource(R.string.picture_size, info.width, info.height),
            )
            CardRow(
                stringResource(R.string.check_size),
                good,
                value = Formatter.formatShortFileSize(context, info.bytes),
            )
            CardRow(
                stringResource(R.string.check_archives),
                good,
                value = if (info.archives == 0) {
                    stringResource(R.string.loose_files)
                } else {
                    pluralStringResource(R.plurals.archives, info.archives, info.archives)
                },
            )
            if (game.saves > 0) {
                CardRow(
                    stringResource(R.string.check_saves),
                    good,
                    text = stringResource(R.string.saves_kept),
                    value = game.saves.toString(),
                )
            }
            CardRow(
                stringResource(R.string.check_font),
                if (info.hasFont) good else Icons.Outlined.Warning,
                text = if (info.hasFont) null else stringResource(R.string.font_note),
                value = stringResource(if (info.hasFont) R.string.font_included else R.string.font_not_included),
            )
        }
    }
}
