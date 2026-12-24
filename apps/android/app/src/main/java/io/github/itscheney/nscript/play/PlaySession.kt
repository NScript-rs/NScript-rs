// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.play

import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.view.Surface
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.itscheney.nscript.NScriptApp
import io.github.itscheney.nscript.Native
import io.github.itscheney.nscript.engine.Engine
import io.github.itscheney.nscript.engine.EngineException
import io.github.itscheney.nscript.engine.PlayState
import io.github.itscheney.nscript.engine.Stage
import io.github.itscheney.nscript.engine.request
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.json.JSONArray
import org.json.JSONObject

/** One running game of the engine. */
@OptIn(ExperimentalCoroutinesApi::class)
class PlaySession(private val app: NScriptApp, private val game: Long) {
    var state by mutableStateOf(PlayState())
        private set

    /** Another app has the sound, and the game waits. */
    var lostFocus by mutableStateOf(false)
        private set

    /** Commands go one after the other, so that a resume cannot overtake a pause. */
    private val inOrder = Dispatchers.IO.limitedParallelism(1)
    private var isAway = false
    private var isPaused = false
    private var isClosed = false
    private var lastPause: Job? = null
    private var hasSurface = false

    private val audio = app.getSystemService(AudioManager::class.java)
    private val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
        .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_GAME).build())
        .setOnAudioFocusChangeListener { change ->
            when (change) {
                AudioManager.AUDIOFOCUS_GAIN -> lostFocus = false
                AudioManager.AUDIOFOCUS_LOSS, AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> lostFocus = true
            }
            updatePause()
        }
        .build()

    private val poll: Job = app.scope.launch {
        try {
            while (state.stage == Stage.Loading || state.stage == Stage.Playing) {
                val answer = Engine.call(
                    request("state", "game" to game, "revision" to state.revision, "wait" to 1000),
                )
                state = PlayState.of(answer as JSONObject)
            }
        } catch (_: EngineException) {
            // The game was closed in the meantime.
        }
    }

    init {
        takeFocus()
    }

    private fun takeFocus() {
        lostFocus = audio.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED
    }

    /** The player wants to go on although the sound was taken. */
    fun goOn() {
        takeFocus()
        updatePause()
    }

    /** The app went to the background, or came back. */
    fun setAway(away: Boolean) {
        if (isClosed || away == isAway) return
        isAway = away
        if (away) audio.abandonAudioFocusRequest(focus) else takeFocus()
        updatePause()
        // Android may stop the process soon, so wait until the game has saved. A game that
        // still loads has nothing to save, and waiting for it could take seconds.
        if (away && state.stage == Stage.Playing) runBlocking { lastPause?.join() }
    }

    private fun updatePause() {
        val wanted = isAway || lostFocus
        if (isClosed || wanted == isPaused) return
        isPaused = wanted
        val job = send(request(if (wanted) "pause" else "resume", "game" to game))
        if (wanted) lastPause = job
    }

    private fun send(request: JSONObject): Job = app.scope.launch(inOrder) {
        try {
            Engine.callNow(request)
        } catch (_: EngineException) {
            // A game that ended takes no commands.
        }
    }

    fun setAutomatic(on: Boolean) = send(request("automatic", "game" to game, "on" to on))

    fun setSkipping(on: Boolean) = send(request("skip", "game" to game, "on" to on))

    fun menu() = send(request("menu", "game" to game))

    fun hideText() = send(request("hideText", "game" to game))

    fun next() = send(request("next", "game" to game))

    fun clearMessage() = send(request("clearMessage", "game" to game))

    suspend fun pages(): List<String> = strings("pages")

    suspend fun log(): List<String> = strings("log")

    private suspend fun strings(call: String): List<String> = try {
        val list = Engine.call(request(call, "game" to game)) as JSONArray
        List(list.length()) { list.getString(it) }
    } catch (_: EngineException) {
        emptyList()
    }

    fun showOn(surface: Surface, width: Int, height: Int, scale: Float) {
        if (isClosed) return
        hasSurface = true
        Native.setSurface(game, surface, width, height, scale)
    }

    /** Returns when the surface is no longer used. */
    fun takeSurface() {
        // Without one there is nothing to wait for, and a game that loads would make us wait.
        if (!hasSurface) return
        hasSurface = false
        Native.setSurface(game, null, 0, 0, 1f)
    }

    fun touch(phase: Int, finger: Int, x: Float, y: Float) = Native.touch(game, phase, finger, x, y)

    /** Saves the place and ends the game. The job is done when that has happened. */
    fun close(): Job {
        // First, because a closed game can no longer be told to let go of the surface.
        takeSurface()
        isClosed = true
        poll.cancel()
        audio.abandonAudioFocusRequest(focus)
        return send(request("close", "game" to game))
    }
}
