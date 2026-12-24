// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.play

import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import io.github.itscheney.nscript.AppViewModel
import io.github.itscheney.nscript.R
import io.github.itscheney.nscript.engine.Stage
import kotlinx.coroutines.launch

/** What lies over the play screen. */
private sealed interface Sheet {
    data class Older(val pages: List<String>) : Sheet
    data class Log(val lines: List<String>) : Sheet
}

@Composable
fun PlayScreen(model: AppViewModel, session: PlaySession) {
    val state = session.state
    val preferences = model.app.preferences
    val scope = rememberCoroutineScope()
    val snackbar = remember { SnackbarHostState() }
    var sheet by remember { mutableStateOf<Sheet?>(null) }

    BackHandler {
        if (state.stage == Stage.Playing) session.menu() else model.leaveGame()
    }
    LaunchedEffect(state.stage) {
        if (state.stage == Stage.Ended) model.leaveGame()
    }
    LaunchedEffect(state.message, state.stage) {
        val message = state.message
        if (message != null && state.stage == Stage.Playing) {
            snackbar.showSnackbar(message, withDismissAction = true, duration = SnackbarDuration.Long)
            session.clearMessage()
        }
    }
    val view = LocalView.current
    DisposableEffect(view) {
        view.keepScreenOn = true
        onDispose { view.keepScreenOn = false }
    }

    fun press(control: Control) {
        when (control) {
            Control.Games -> model.leaveGame()
            Control.Menu -> session.menu()
            Control.Auto -> session.setAutomatic(!state.isAutomatic)
            Control.Skip -> session.setSkipping(!state.isSkipping)
            Control.Hide -> session.hideText()
            Control.Older -> {
                session.setAutomatic(false)
                session.setSkipping(false)
                scope.launch { sheet = Sheet.Older(session.pages()) }
            }
        }
    }

    BoxWithConstraints(Modifier.fillMaxSize().background(Color.Black)) {
        val width = constraints.maxWidth
        val height = constraints.maxHeight
        val isLandscape = width > height
        Immersive(isLandscape)

        when (state.stage) {
            Stage.Loading, Stage.Ended -> Loading()
            Stage.Failed -> Failed(
                message = state.message.orEmpty(),
                onLog = { scope.launch { sheet = Sheet.Log(session.log()) } },
                onBack = model::leaveGame,
            )
            Stage.Playing -> {
                val density = LocalDensity.current
                val direction = LocalLayoutDirection.current
                val cutout = WindowInsets.displayCutout
                val cutoutLeft = cutout.getLeft(density, direction)
                val cutoutRight = cutout.getRight(density, direction)
                val top = WindowInsets.statusBars.getTop(density)
                var buttons by remember { mutableIntStateOf(0) }
                val sideways = if (!isLandscape) {
                    null
                } else {
                    landscape(
                        width, height, state.width, state.height,
                        minBar = with(density) { 76.dp.roundToPx() },
                        side = preferences.side,
                        cameraIsRight = cutoutRight > cutoutLeft,
                    )
                }
                val picture = sideways?.picture
                    ?: portrait(width, height, top, buttons, state.width, state.height, preferences.showText)
                // One place in the code, so that turning the phone keeps the same surface.
                Picture(session, picture)
                if (sideways != null) {
                    LandscapeControls(session, sideways, cutoutLeft, cutoutRight, ::press)
                } else {
                    PortraitControls(
                        session, preferences.showText, preferences.textSize,
                        below = picture.top + picture.height,
                        onButtonsHeight = { buttons = it },
                        press = ::press,
                    )
                }
            }
        }

        if (session.lostFocus && state.stage == Stage.Playing) {
            Button(
                onClick = session::goOn,
                colors = ButtonDefaults.buttonColors(PlayAccent, PlayOnAccent),
                modifier = Modifier.align(Alignment.Center),
            ) {
                Text(stringResource(R.string.paused) + " \u00B7 " + stringResource(R.string.continue_game))
            }
        }
        SnackbarHost(snackbar, Modifier.align(Alignment.BottomCenter).navigationBarsPadding())
    }

    when (val open = sheet) {
        is Sheet.Older -> TextSheet(
            open.pages,
            empty = stringResource(R.string.older_empty),
            onDismiss = { sheet = null },
        )
        is Sheet.Log -> TextSheet(open.lines, empty = stringResource(R.string.log_empty), onDismiss = { sheet = null })
        null -> {}
    }
}

/** Held sideways, the game has the whole screen; a swipe brings the system bars back for a moment. */
@Composable
private fun Immersive(isOn: Boolean) {
    val window = LocalActivity.current?.window ?: return
    val view = LocalView.current
    DisposableEffect(window, isOn) {
        val bars = WindowCompat.getInsetsController(window, view)
        bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        if (isOn) bars.hide(WindowInsetsCompat.Type.systemBars())
        onDispose { bars.show(WindowInsetsCompat.Type.systemBars()) }
    }
}

@Composable
private fun Loading() {
    val label = stringResource(R.string.loading)
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        CircularProgressIndicator(Modifier.semantics { contentDescription = label }, color = PlayAccent)
    }
}

@Composable
private fun Failed(message: String, onLog: () -> Unit, onBack: () -> Unit) {
    Column(
        Modifier.fillMaxSize().safeDrawingPadding().padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(message, color = PlayText, textAlign = TextAlign.Center)
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            OutlinedButton(onClick = onLog) { Text(stringResource(R.string.log), color = PlayAccent) }
            Button(onClick = onBack, colors = ButtonDefaults.buttonColors(PlayAccent, PlayOnAccent)) {
                Text(stringResource(R.string.back_to_games))
            }
        }
    }
}
