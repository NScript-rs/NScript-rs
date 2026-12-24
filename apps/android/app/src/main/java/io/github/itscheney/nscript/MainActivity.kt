// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript

import android.content.Intent
import android.media.AudioManager
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.compose.runtime.Composable
import io.github.itscheney.nscript.add.CheckScreen
import io.github.itscheney.nscript.add.CopyScreen
import io.github.itscheney.nscript.add.ReceiveScreen
import io.github.itscheney.nscript.library.GameScreen
import io.github.itscheney.nscript.library.LibraryScreen
import io.github.itscheney.nscript.play.PlayScreen
import io.github.itscheney.nscript.saves.SavesScreen
import io.github.itscheney.nscript.settings.HelpScreen
import io.github.itscheney.nscript.settings.LicencesScreen
import io.github.itscheney.nscript.settings.SettingsScreen
import io.github.itscheney.nscript.ui.NScriptTheme

class MainActivity : ComponentActivity() {
    private val model: AppViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        // The black bars of a game reach around the camera. Android 15 does this by itself.
        window.attributes = window.attributes.apply {
            layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
        }
        volumeControlStream = AudioManager.STREAM_MUSIC
        setContent {
            NScriptTheme(isPlaying = model.screen == Screen.Play) { App(model) }
        }
        if (savedInstanceState == null) openFrom(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        openFrom(intent)
    }

    /** Tests can name a game to open, in debug builds only. */
    private fun openFrom(intent: Intent) {
        if (BuildConfig.DEBUG) intent.getStringExtra("open")?.let(model::openDirectly)
    }

    override fun onStart() {
        super.onStart()
        model.session?.setAway(false)
    }

    override fun onResume() {
        super.onResume()
        model.refresh()
    }

    override fun onStop() {
        // Before the process can be stopped, the game has saved.
        if (!isChangingConfigurations) model.session?.setAway(true)
        super.onStop()
    }
}

@Composable
private fun App(model: AppViewModel) {
    val screen = model.screen
    // The play screen has its own idea of "back".
    BackHandler(enabled = screen != Screen.Library && screen != Screen.Play) { model.back() }
    when (screen) {
        Screen.Library -> LibraryScreen(model)
        Screen.Copy -> CopyScreen(model)
        is Screen.Check -> CheckScreen(model, screen.id)
        Screen.Receive -> ReceiveScreen(model)
        is Screen.GamePage -> GameScreen(model, screen.id)
        is Screen.Saves -> SavesScreen(model, screen.id)
        is Screen.Settings -> SettingsScreen(model, screen.id)
        is Screen.Help -> HelpScreen(model, screen)
        Screen.Licences -> LicencesScreen(model)
        Screen.Play -> model.session?.let { PlayScreen(model, it) }
    }
}
