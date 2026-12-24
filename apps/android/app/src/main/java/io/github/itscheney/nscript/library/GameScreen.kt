// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.library

import android.text.format.Formatter
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.Folder
import androidx.compose.material.icons.outlined.PlayArrow
import androidx.compose.material.icons.outlined.SaveAlt
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material3.Button
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import io.github.itscheney.nscript.AppViewModel
import io.github.itscheney.nscript.R
import io.github.itscheney.nscript.Screen
import io.github.itscheney.nscript.engine.Engine
import io.github.itscheney.nscript.engine.request
import io.github.itscheney.nscript.ui.Card
import io.github.itscheney.nscript.ui.CardRow
import io.github.itscheney.nscript.ui.Confirm
import io.github.itscheney.nscript.ui.Page
import kotlinx.coroutines.launch

/** Everything that can be done with one game. */
@Composable
fun GameScreen(model: AppViewModel, id: String) {
    val game = model.game(id) ?: return
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var isRemoving by remember { mutableStateOf(false) }
    val big = Modifier.fillMaxWidth().heightIn(min = 52.dp)

    Page(title = "", onBack = model::back) {
        GamePicture(
            game.lastPicture ?: game.cover,
            game.title,
            Modifier.fillMaxWidth().aspectRatio(4f / 3f).clip(RoundedCornerShape(16.dp)),
        )
        Column {
            Text(game.title, style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.Black)
            game.continuedAt?.let {
                Text(stoppedAt(context, it), color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            game.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        }
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (game.continuedAt != null) {
                Button(onClick = { model.play(id, resumes = true) }, big) {
                    Icon(Icons.Outlined.PlayArrow, null, Modifier.padding(end = 8.dp))
                    Text(stringResource(R.string.continue_game))
                }
                FilledTonalButton(onClick = { model.play(id, resumes = false) }, big) {
                    Text(stringResource(R.string.start_at_title))
                }
            } else {
                Button(onClick = { model.play(id, resumes = false) }, big) {
                    Icon(Icons.Outlined.PlayArrow, null, Modifier.padding(end = 8.dp))
                    Text(stringResource(R.string.start))
                }
            }
        }
        Card {
            CardRow(
                stringResource(R.string.saves),
                Icons.Outlined.SaveAlt,
                value = game.saves.toString(),
                onClick = { model.show(Screen.Saves(id)) },
            )
            CardRow(
                stringResource(R.string.game_settings),
                Icons.Outlined.Tune,
                onClick = { model.show(Screen.Settings(id)) },
            )
            game.info?.let {
                CardRow(
                    stringResource(R.string.files),
                    Icons.Outlined.Folder,
                    value = Formatter.formatShortFileSize(context, it.bytes),
                )
            }
            CardRow(
                stringResource(R.string.remove_game),
                Icons.Outlined.Delete,
                color = MaterialTheme.colorScheme.error,
                onClick = { isRemoving = true },
            )
        }
    }

    if (isRemoving) {
        Confirm(
            title = stringResource(R.string.remove_title, game.title),
            text = stringResource(R.string.remove_text),
            action = stringResource(R.string.remove),
            onConfirm = {
                isRemoving = false
                scope.launch {
                    model.runEngine {
                        Engine.call(request("removeGame", "folders" to model.app.folders.json(), "id" to id))
                        model.app.preferences.setEncoding(id, null)
                        model.toLibrary()
                    }
                    model.refresh()
                }
            },
            onDismiss = { isRemoving = false },
        )
    }
}
