// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.settings

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import io.github.itscheney.nscript.play.ButtonSide

enum class SkipMode(val skipsNewText: Boolean?) { AsGame(null), AllText(true), ReadText(false) }

/** The settings, which screens can watch. */
class Preferences(context: Context) {
    private val kept = context.getSharedPreferences("settings", Context.MODE_PRIVATE)

    var showText by watched(kept.getBoolean("showText", true)) { putBoolean("showText", it) }
    var textSize by watched(kept.getInt("textSize", 20)) { putInt("textSize", it) }
    var smooth by watched(kept.getBoolean("smooth", true)) { putBoolean("smooth", it) }
    var skip by watched(SkipMode.entries[kept.getInt("skip", 0).coerceIn(0, 2)]) { putInt("skip", it.ordinal) }
    var side by watched(ButtonSide.entries[kept.getInt("side", 0).coerceIn(0, 2)]) { putInt("side", it.ordinal) }
    var seenHelp by watched(kept.getBoolean("seenHelp", false)) { putBoolean("seenHelp", it) }

    /** Changes when an encoding changes, so that screens read it again. */
    private var encodings by mutableIntStateOf(0)

    /** The script encoding of one game, or null to find it out. */
    fun encoding(id: String): String? {
        encodings
        return kept.getString("encoding:$id", null)
    }

    fun setEncoding(id: String, encoding: String?) {
        kept.edit { if (encoding == null) remove("encoding:$id") else putString("encoding:$id", encoding) }
        encodings++
    }

    private fun <T> watched(first: T, write: android.content.SharedPreferences.Editor.(T) -> Unit) =
        object : kotlin.properties.ReadWriteProperty<Any?, T> {
            private val state = mutableStateOf(first)

            override fun getValue(thisRef: Any?, property: kotlin.reflect.KProperty<*>) = state.value

            override fun setValue(thisRef: Any?, property: kotlin.reflect.KProperty<*>, value: T) {
                state.value = value
                kept.edit { write(value) }
            }
        }
}
