// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.add

import android.net.Uri
import android.os.ParcelFileDescriptor
import android.os.storage.StorageManager
import android.system.Os
import android.system.OsConstants
import android.text.format.Formatter
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.itscheney.nscript.NScriptApp
import io.github.itscheney.nscript.Native
import io.github.itscheney.nscript.R
import io.github.itscheney.nscript.engine.Engine
import io.github.itscheney.nscript.engine.ImportState
import io.github.itscheney.nscript.engine.request
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File

/** A game that is being copied or unpacked. A total of 0 is not known yet. */
data class ImportTask(
    val name: String,
    val done: Long = 0,
    val total: Long = 0,
    val id: String? = null,
    val error: String? = null,
) {
    val isRunning get() = id == null && error == null
}

/** Copies one game at a time. It belongs to the app, so it goes on when its screen is left. */
class Importer(private val app: NScriptApp) {
    var task by mutableStateOf<ImportTask?>(null)
        private set
    private var job: Job? = null

    fun fromFolder(tree: Uri) = start { copyFolder(tree) }

    fun fromArchive(file: Uri) = start { unpack(file) }

    /** Stops a running copy, or forgets one that is over. */
    fun dismiss() {
        job?.cancel()
        job = null
        task = null
    }

    private fun start(work: suspend () -> String) {
        if (task?.isRunning == true) return
        task = ImportTask("")
        job = app.scope.launch {
            try {
                app.ready.await()
                val id = work()
                task = task?.copy(id = id)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                ensureActive()
                task = task?.copy(error = e.message ?: app.getString(R.string.cannot_read))
            }
        }
    }

    private suspend fun copyFolder(tree: Uri): String = withContext(Dispatchers.IO) {
        val folder = TreeCopy(app.contentResolver, tree)
        val name = folder.name()
        report(ImportTask(name))
        val files = folder.list { ensureActive() }
        val total = files.sumOf { it.size }
        checkSpace(total)
        val incoming = File(Engine.callNow(request("newFolder", "folders" to app.folders.json())) as String)
        var adopted = false
        try {
            var done = 0L
            var shown = 0L
            for (file in files) {
                folder.copy(file, incoming) { bytes ->
                    ensureActive()
                    done += bytes
                    // The screen needs no more than some ten steps a second.
                    val now = System.nanoTime()
                    if (now - shown > 100_000_000) {
                        shown = now
                        report(ImportTask(name, done, total))
                    }
                }
            }
            val id = Engine.callNow(
                request("adopt", "folders" to app.folders.json(), "path" to incoming.path, "name" to name),
            ) as String
            adopted = true
            id
        } finally {
            if (!adopted) incoming.deleteRecursively()
        }
    }

    /** On the main thread, where a stopped copy can no longer change the screen. */
    private suspend fun report(now: ImportTask) = withContext(Dispatchers.Main) { task = now }

    /** Counts the cached files of other apps as free, which the system deletes when needed. */
    private fun checkSpace(bytes: Long) {
        val storage = app.getSystemService(StorageManager::class.java)
        val free = storage.getAllocatableBytes(storage.getUuidForPath(app.folders.games))
        check(free > bytes) { app.getString(R.string.no_space, Formatter.formatShortFileSize(app, bytes)) }
    }

    private suspend fun unpack(uri: Uri): String {
        val name = displayName(app.contentResolver, uri) ?: "Game"
        task = ImportTask(name)
        // Once the engine has started, its number is needed to stop it.
        val import = withContext(NonCancellable + Dispatchers.IO) { startImport(uri, name) }
        try {
            while (true) {
                val json = Engine.call(request("importState", "import" to import)) as JSONObject
                val state = ImportState.of(json)
                state.error?.let { error(it) }
                state.id?.let { return it }
                task = ImportTask(name, state.done, state.total)
                delay(200)
            }
        } finally {
            // Also stops the unpacking if the player gave up.
            withContext(NonCancellable) { Engine.call(request("endImport", "import" to import)) }
        }
    }

    private fun startImport(uri: Uri, name: String): Long {
        val file = checkNotNull(app.contentResolver.openFileDescriptor(uri, "r")) {
            app.getString(R.string.cannot_read)
        }
        file.use {
            if (isSeekable(it)) {
                return Native.importFile(it.detachFd(), name, app.folders.games.path)
            }
        }
        // Some providers give a stream, but unpacking needs to jump around in the file.
        val copy = File(app.cacheDir, "incoming-archive")
        try {
            checkNotNull(app.contentResolver.openInputStream(uri)).use { from ->
                copy.outputStream().use { from.copyTo(it) }
            }
            return (
                Engine.callNow(
                    request("startImport", "folders" to app.folders.json(), "path" to copy.path, "name" to name),
                ) as Number
                ).toLong()
        } finally {
            // The engine keeps the file open, so it can go at once.
            copy.delete()
        }
    }

    private fun isSeekable(file: ParcelFileDescriptor) =
        runCatching { Os.lseek(file.fileDescriptor, 0, OsConstants.SEEK_CUR) }.isSuccess
}
