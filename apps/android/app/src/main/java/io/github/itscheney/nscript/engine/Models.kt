// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.engine

import org.json.JSONArray
import org.json.JSONObject

/** `optString` would turn a JSON null into the word "null". */
private fun JSONObject.stringOrNull(name: String): String? = if (isNull(name)) null else getString(name)

private fun JSONObject.longOrNull(name: String): Long? = if (isNull(name)) null else getLong(name)

private fun JSONArray.strings(): List<String> = List(length()) { getString(it) }

/** What is known about a game whose script could be read. */
data class Info(
    val title: String,
    val encoding: String,
    val width: Int,
    val height: Int,
    val archives: Int,
    val hasFont: Boolean,
    val bytes: Long,
)

data class Game(
    val id: String,
    val info: Info?,
    val error: String?,
    val saves: Int,
    val continuedAt: Long?,
    val cover: String?,
    val lastPicture: String?,
) {
    val title: String get() = info?.title ?: id

    companion object {
        /** The info is flattened into the game and missing if there is an error. */
        fun of(json: JSONObject) = Game(
            id = json.getString("id"),
            info = if (!json.has("title")) {
                null
            } else {
                Info(
                    title = json.getString("title"),
                    encoding = json.getString("encoding"),
                    width = json.getInt("width"),
                    height = json.getInt("height"),
                    archives = json.getInt("archives"),
                    hasFont = json.getBoolean("hasFont"),
                    bytes = json.getLong("bytes"),
                )
            },
            error = json.stringOrNull("error"),
            saves = json.getInt("saves"),
            continuedAt = json.longOrNull("continuedAt"),
            cover = json.stringOrNull("cover"),
            lastPicture = json.stringOrNull("lastPicture"),
        )

        fun list(json: JSONArray) = List(json.length()) { of(json.getJSONObject(it)) }
    }
}

data class Slot(val number: Int, val savedAt: Long?) {
    companion object {
        fun list(json: JSONArray) = List(json.length()) {
            val slot = json.getJSONObject(it)
            Slot(slot.getInt("number"), slot.longOrNull("savedAt"))
        }
    }
}

data class ImportState(val done: Long, val total: Long, val id: String?, val error: String?) {
    companion object {
        fun of(json: JSONObject) = ImportState(
            json.getLong("done"),
            json.getLong("total"),
            json.stringOrNull("id"),
            json.stringOrNull("error"),
        )
    }
}

data class ReceiverState(
    val address: String? = null,
    val isConnected: Boolean = false,
    val isReceiving: Boolean = false,
    val done: Long = 0,
    val total: Long = 0,
    val file: String = "",
    val games: List<String> = emptyList(),
    val error: String? = null,
) {
    companion object {
        fun of(json: JSONObject) = ReceiverState(
            address = json.stringOrNull("address"),
            isConnected = json.getBoolean("isConnected"),
            isReceiving = json.getBoolean("isReceiving"),
            done = json.getLong("done"),
            total = json.getLong("total"),
            file = json.getString("file"),
            games = json.getJSONArray("games").strings(),
            error = json.stringOrNull("error"),
        )
    }
}

enum class Stage { Loading, Playing, Ended, Failed }

/** What the app shows around the picture of a running game. */
data class PlayState(
    val revision: Long = 0,
    val stage: Stage = Stage.Loading,
    val width: Int = 0,
    val height: Int = 0,
    val page: String = "",
    val isAutomatic: Boolean = false,
    val isSkipping: Boolean = false,
    val message: String? = null,
) {
    companion object {
        fun of(json: JSONObject) = PlayState(
            revision = json.getLong("revision"),
            stage = when (json.getString("stage")) {
                "playing" -> Stage.Playing
                "ended" -> Stage.Ended
                "failed" -> Stage.Failed
                else -> Stage.Loading
            },
            width = json.getInt("width"),
            height = json.getInt("height"),
            page = json.getString("page"),
            isAutomatic = json.getBoolean("isAutomatic"),
            isSkipping = json.getBoolean("isSkipping"),
            message = json.stringOrNull("message"),
        )
    }
}
