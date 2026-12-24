// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript

import android.content.Context
import android.view.Surface

/** The Rust engine. The names are fixed by `crates/mobile/src/android.rs`. */
object Native {
    init {
        System.loadLibrary("nscript_mobile")
    }

    /** Must be the first call, so that the audio library knows the app. */
    @JvmStatic external fun init(context: Context)

    @JvmStatic external fun call(request: String): String

    /** Takes over the file descriptor. */
    @JvmStatic external fun importFile(fd: Int, name: String, gamesDir: String): Long

    /** A null surface takes it back; it is no longer used when this returns. */
    @JvmStatic external fun setSurface(game: Long, surface: Surface?, width: Int, height: Int, scale: Float)

    @JvmStatic external fun touch(game: Long, phase: Int, finger: Int, x: Float, y: Float)
}
