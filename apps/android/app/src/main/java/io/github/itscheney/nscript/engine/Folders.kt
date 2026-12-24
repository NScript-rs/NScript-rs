// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.engine

import android.content.Context
import org.json.JSONObject
import java.io.File

/** Where the engine finds its files. It needs real paths. */
class Folders(context: Context) {
    val games: File = context.getExternalFilesDir("games") ?: File(context.filesDir, "games")
    val data = File(context.filesDir, "data")

    /** Fonts and instruments, copied out of the app. */
    val shared = File(context.filesDir, "shared")

    val japaneseFont = File(shared, "BIZUDGothic-Regular.ttf")
    val chineseFont = File(shared, "NotoSansSC-Regular.otf")
    val soundfont = File(shared, "TimGM6mb.sf2")

    fun json(): JSONObject = JSONObject().put("games", games.path).put("data", data.path)
}

/** Copies the bundled files out once for each installed version of the app. */
fun installShared(context: Context, folders: Folders) {
    val version = context.packageManager.getPackageInfo(context.packageName, 0).let {
        "${it.longVersionCode} ${it.lastUpdateTime}"
    }
    val stamp = File(folders.shared, "version")
    val names = context.assets.list("shared").orEmpty()
    if (stamp.isFile && stamp.readText() == version && names.all { File(folders.shared, it).isFile }) return
    folders.shared.mkdirs()
    for (name in names) {
        // A copy that was cut off must not look like a whole file.
        val unfinished = File(folders.shared, "$name.tmp")
        context.assets.open("shared/$name").use { from -> unfinished.outputStream().use { from.copyTo(it) } }
        check(unfinished.renameTo(File(folders.shared, name))) { "cannot write $name" }
    }
    stamp.writeText(version)
}
