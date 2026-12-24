// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript

import android.app.Application
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import io.github.itscheney.nscript.engine.Engine
import io.github.itscheney.nscript.engine.Game
import io.github.itscheney.nscript.engine.request
import io.github.itscheney.nscript.play.PlaySession
import kotlinx.coroutines.launch
import org.json.JSONArray

sealed interface Screen {
    data object Library : Screen
    data object Copy : Screen
    data class Check(val id: String) : Screen
    data object Receive : Screen
    data class GamePage(val id: String) : Screen
    data class Saves(val id: String) : Screen

    /** The settings of all games, or with the extra ones of one game. */
    data class Settings(val id: String?) : Screen

    /** With a game it is shown before that game starts. */
    data class Help(val then: String?, val resumes: Boolean = false) : Screen
    data object Licences : Screen
    data object Play : Screen
}

/** Where the app is. It outlives the activity, so that a running game does too. */
class AppViewModel(application: Application) : AndroidViewModel(application) {
    val app = application as NScriptApp

    private val stack = mutableStateListOf<Screen>(Screen.Library)
    val screen: Screen get() = stack.last()

    /** Null until the first answer. */
    var games by mutableStateOf<List<Game>?>(null)
        private set
    var error by mutableStateOf<String?>(null)
    var session by mutableStateOf<PlaySession?>(null)
        private set
    private var isStarting = false

    fun game(id: String) = games?.find { it.id == id }

    fun show(screen: Screen) {
        if (screen != this.screen) stack.add(screen)
    }

    /** For screens that are over once their job is done. */
    fun replace(screen: Screen) {
        stack[stack.lastIndex] = screen
    }

    fun back() {
        if (stack.size > 1) stack.removeAt(stack.lastIndex)
    }

    fun toLibrary() {
        while (stack.size > 1) stack.removeAt(stack.lastIndex)
    }

    fun refresh() {
        viewModelScope.launch {
            runEngine {
                app.ready.await()
                games = Game.list(Engine.call(request("library", "folders" to app.folders.json())) as JSONArray)
            }
        }
    }

    /** Runs engine calls and keeps what went wrong for the screen. */
    suspend fun runEngine(work: suspend () -> Unit) {
        try {
            work()
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            error = e.message
        }
    }

    /** Starts a game, after the help about touches the first time. */
    fun play(id: String, resumes: Boolean) {
        if (app.preferences.seenHelp) start(id, resumes) else show(Screen.Help(id, resumes))
    }

    /** For tests: opens a game as a tap on it would, without the help. */
    fun openDirectly(id: String) {
        viewModelScope.launch {
            runEngine {
                app.ready.await()
                val list = Game.list(Engine.call(request("library", "folders" to app.folders.json())) as JSONArray)
                list.find { it.id == id }?.let { start(id, it.continuedAt != null) }
            }
        }
    }

    fun start(id: String, resumes: Boolean) {
        if (isStarting || session != null) return
        isStarting = true
        viewModelScope.launch {
            runEngine {
                app.ready.await()
                val preferences = app.preferences
                val folders = app.folders
                val handle = Engine.call(
                    request(
                        "open",
                        "folders" to folders.json(),
                        "id" to id,
                        "japaneseFont" to folders.japaneseFont.path,
                        "chineseFont" to folders.chineseFont.path,
                        "soundfont" to folders.soundfont.path,
                        "encoding" to preferences.encoding(id),
                        "smooth" to preferences.smooth,
                        "skipsNewText" to preferences.skip.skipsNewText,
                        "resumes" to resumes,
                    ),
                ) as Number
                session = PlaySession(app, handle.toLong())
                toLibrary()
                stack.add(Screen.Play)
            }
            isStarting = false
        }
    }

    /** Saves the place, ends the game and shows the library. */
    fun leaveGame() {
        val leaving = session ?: return
        session = null
        toLibrary()
        // Closing waits for the game to save, and the list should show the result.
        val closed = leaving.close()
        app.scope.launch {
            closed.join()
            refresh()
        }
    }

    override fun onCleared() {
        session?.close()
    }
}
