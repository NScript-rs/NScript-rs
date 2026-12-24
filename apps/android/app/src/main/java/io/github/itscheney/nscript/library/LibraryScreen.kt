// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.library

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.MoreHoriz
import androidx.compose.material.icons.outlined.PlayArrow
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.itscheney.nscript.AppViewModel
import io.github.itscheney.nscript.R
import io.github.itscheney.nscript.Screen
import io.github.itscheney.nscript.add.AddSheet
import io.github.itscheney.nscript.add.ImportTask
import io.github.itscheney.nscript.engine.Game

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LibraryScreen(model: AppViewModel) {
    var isAdding by rememberSaveable { mutableStateOf(false) }
    val snackbar = remember { SnackbarHostState() }
    val task = model.app.importer.task
    val games = model.games

    LaunchedEffect(task?.id) { model.refresh() }
    LaunchedEffect(model.error) {
        model.error?.let {
            model.error = null
            snackbar.showSnackbar(it)
        }
    }

    // Only one game is copied at a time.
    val add = { if (task == null) isAdding = true else model.show(Screen.Copy) }
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.games)) },
                actions = {
                    IconButton(onClick = { model.show(Screen.Settings(null)) }) {
                        Icon(Icons.Outlined.Tune, stringResource(R.string.settings))
                    }
                },
            )
        },
        floatingActionButton = {
            if (!games.isNullOrEmpty()) {
                ExtendedFloatingActionButton(
                    text = { Text(stringResource(R.string.add_game)) },
                    icon = { Icon(Icons.Outlined.Add, null) },
                    onClick = add,
                )
            }
        },
        snackbarHost = { SnackbarHost(snackbar) },
    ) { padding ->
        Column(Modifier.fillMaxSize().padding(padding)) {
            if (task != null) CopyNotice(task) { model.show(Screen.Copy) }
            when {
                games == null -> {}
                games.isEmpty() -> Empty(add)
                else -> Games(model, games)
            }
        }
    }
    if (isAdding) AddSheet(model) { isAdding = false }
}

@Composable
private fun Empty(onAdd: () -> Unit) {
    Column(
        Modifier.fillMaxSize().padding(32.dp),
        verticalArrangement = Arrangement.spacedBy(20.dp, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(stringResource(R.string.empty_library), Modifier.widthIn(max = 420.dp), textAlign = TextAlign.Center)
        Button(onClick = onAdd, Modifier.heightIn(min = 48.dp)) {
            Icon(Icons.Outlined.Add, null, Modifier.padding(end = 8.dp))
            Text(stringResource(R.string.add_game))
        }
    }
}

/** A copy that goes on while the player is in the library. */
@Composable
private fun CopyNotice(task: ImportTask, onClick: () -> Unit) {
    Surface(
        onClick = onClick,
        shape = RoundedCornerShape(16.dp),
        color = MaterialTheme.colorScheme.surfaceContainer,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
    ) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            val text = when {
                task.error != null -> R.string.adding_failed
                task.id != null -> R.string.added_name
                else -> R.string.copying_name
            }
            Text(stringResource(text, task.name))
            if (task.isRunning) {
                if (task.total > 0) {
                    LinearProgressIndicator(
                        progress = { task.done.toFloat() / task.total },
                        modifier = Modifier.fillMaxWidth(),
                    )
                } else {
                    LinearProgressIndicator(Modifier.fillMaxWidth())
                }
            }
        }
    }
}

@Composable
private fun Games(model: AppViewModel, games: List<Game>) {
    // The list starts with the game that was played last.
    val latest = games.first().takeIf { it.continuedAt != null }
    LazyVerticalGrid(
        columns = GridCells.Adaptive(150.dp),
        contentPadding = PaddingValues(start = 16.dp, top = 8.dp, end = 16.dp, bottom = 96.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        if (latest != null) {
            item(key = "latest " + latest.id, span = { GridItemSpan(maxLineSpan) }) {
                Box(Modifier.fillMaxWidth(), Alignment.Center) { ContinueCard(model, latest) }
            }
        }
        items(if (latest == null) games else games.drop(1), key = { it.id }) { GameTile(model, it) }
    }
}

/** A tap on a game goes on with it, or starts it. */
private fun open(model: AppViewModel, game: Game) {
    if (game.error != null) {
        model.show(Screen.GamePage(game.id))
    } else {
        model.play(game.id, resumes = game.continuedAt != null)
    }
}

@Composable
private fun ContinueCard(model: AppViewModel, game: Game) {
    val context = LocalContext.current
    Surface(
        shape = RoundedCornerShape(28.dp),
        color = MaterialTheme.colorScheme.surfaceContainer,
        modifier = Modifier.widthIn(max = 520.dp).fillMaxWidth(),
    ) {
        Column {
            GamePicture(
                game.lastPicture ?: game.cover,
                game.title,
                Modifier.fillMaxWidth().aspectRatio(380f / 196f).clickable { open(model, game) },
            )
            Row(Modifier.padding(start = 20.dp, top = 14.dp, end = 8.dp, bottom = 14.dp), Arrangement.spacedBy(8.dp)) {
                Column(Modifier.weight(1f).align(Alignment.CenterVertically)) {
                    Text(game.title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                    Text(
                        stoppedAt(context, game.continuedAt ?: 0),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Button(
                    onClick = { open(model, game) },
                    modifier = Modifier.heightIn(min = 48.dp).align(Alignment.CenterVertically),
                ) {
                    Icon(Icons.Outlined.PlayArrow, null, Modifier.padding(end = 6.dp))
                    Text(stringResource(R.string.continue_game))
                }
                IconButton(
                    onClick = { model.show(Screen.GamePage(game.id)) },
                    modifier = Modifier.align(Alignment.CenterVertically),
                ) {
                    Icon(Icons.Outlined.MoreHoriz, stringResource(R.string.about_game, game.title))
                }
            }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun GameTile(model: AppViewModel, game: Game) {
    val context = LocalContext.current
    Column(
        Modifier.combinedClickable(
            onClick = { open(model, game) },
            onLongClickLabel = stringResource(R.string.about_game, game.title),
            onLongClick = { model.show(Screen.GamePage(game.id)) },
        ),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        GamePicture(game.cover, game.title, Modifier.fillMaxWidth().aspectRatio(4f / 3f).clip(RoundedCornerShape(10.dp)))
        Row {
            Column(Modifier.weight(1f).padding(top = 4.dp)) {
                Text(game.title, fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(
                    if (game.error != null) stringResource(R.string.script_error) else lastPlayed(context, game.continuedAt),
                    style = MaterialTheme.typography.bodySmall,
                    color = if (game.error != null) {
                        MaterialTheme.colorScheme.error
                    } else {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    },
                )
            }
            IconButton(onClick = { model.show(Screen.GamePage(game.id)) }) {
                Icon(Icons.Outlined.MoreHoriz, stringResource(R.string.about_game, game.title))
            }
        }
    }
}
