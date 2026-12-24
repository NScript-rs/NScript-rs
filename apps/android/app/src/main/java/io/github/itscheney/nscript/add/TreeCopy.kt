// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.add

import android.content.ContentResolver
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.OpenableColumns
import java.io.File

/** A file in the picked folder. `path` is from that folder. */
class TreeFile(val documentId: String, val path: String, val size: Long)

/** A name that stays inside its folder, or null. Providers are other apps, so names are checked. */
fun safeName(name: String): String? =
    name.takeIf { it.isNotEmpty() && it != "." && it != ".." && '/' !in it && '\u0000' !in it }

fun displayName(resolver: ContentResolver, uri: Uri): String? =
    resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
        if (it.moveToFirst()) it.getString(0) else null
    }

/** Reads a picked folder with plain queries, which is much faster than `DocumentFile`. */
class TreeCopy(private val resolver: ContentResolver, private val tree: Uri) {
    private val root = DocumentsContract.getTreeDocumentId(tree)

    private fun document(id: String) = DocumentsContract.buildDocumentUriUsingTree(tree, id)

    fun name(): String = displayName(resolver, document(root)) ?: "Game"

    fun list(checkStopped: () -> Unit): List<TreeFile> {
        val files = mutableListOf<TreeFile>()
        val folders = ArrayDeque(listOf(root to ""))
        val columns = arrayOf(
            Document.COLUMN_DOCUMENT_ID,
            Document.COLUMN_DISPLAY_NAME,
            Document.COLUMN_MIME_TYPE,
            Document.COLUMN_SIZE,
        )
        while (folders.isNotEmpty()) {
            checkStopped()
            val (id, path) = folders.removeFirst()
            val children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, id)
            checkNotNull(resolver.query(children, columns, null, null, null)).use {
                while (it.moveToNext()) {
                    val name = safeName(it.getString(1)) ?: continue
                    if (it.getString(2) == Document.MIME_TYPE_DIR) {
                        folders.add(it.getString(0) to "$path$name/")
                    } else {
                        files.add(TreeFile(it.getString(0), path + name, it.getLong(3)))
                    }
                }
            }
        }
        return files
    }

    /** `progress` hears about each block and may throw to stop. */
    suspend fun copy(file: TreeFile, into: File, progress: suspend (Int) -> Unit) {
        val target = File(into, file.path)
        target.parentFile?.mkdirs()
        val buffer = ByteArray(256 * 1024)
        checkNotNull(resolver.openInputStream(document(file.documentId))).use { from ->
            target.outputStream().use { to ->
                while (true) {
                    val count = from.read(buffer)
                    if (count < 0) break
                    to.write(buffer, 0, count)
                    progress(count)
                }
            }
        }
    }
}
