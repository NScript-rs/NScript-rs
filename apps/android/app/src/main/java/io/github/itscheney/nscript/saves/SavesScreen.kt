// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.saves

import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.OpenDocument
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.FileDownload
import androidx.compose.material.icons.outlined.Share
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import io.github.itscheney.nscript.AppViewModel
import io.github.itscheney.nscript.R
import io.github.itscheney.nscript.add.displayName
import io.github.itscheney.nscript.add.safeName
import io.github.itscheney.nscript.engine.Engine
import io.github.itscheney.nscript.engine.Slot
import io.github.itscheney.nscript.engine.request
import io.github.itscheney.nscript.library.GamePicture
import io.github.itscheney.nscript.library.savedAt
import io.github.itscheney.nscript.ui.Card
import io.github.itscheney.nscript.ui.CardRow
import io.github.itscheney.nscript.ui.Confirm
import io.github.itscheney.nscript.ui.Page
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import java.io.File

@Composable
fun SavesScreen(model: AppViewModel, id: String) {
    val game = model.game(id) ?: return
    val context = LocalContext.current
    val resources = LocalResources.current
    val scope = rememberCoroutineScope()
    val snackbar = remember { SnackbarHostState() }
    var slots by remember { mutableStateOf<List<Slot>>(emptyList()) }
    var changes by remember { mutableIntStateOf(0) }
    var deleting by remember { mutableStateOf<Int?>(null) }
    val folders = model.app.folders

    LaunchedEffect(id, changes) {
        model.runEngine {
            slots = Slot.list(Engine.call(request("saves", "folders" to folders.json(), "id" to id)) as JSONArray)
        }
    }
    LaunchedEffect(model.error) {
        model.error?.let {
            model.error = null
            snackbar.showSnackbar(it)
        }
    }

    val bring = rememberLauncherForActivityResult(OpenDocument()) { uri ->
        if (uri != null) {
            scope.launch {
                model.runEngine {
                    val count = bringSaves(context, model, id, uri)
                    changes++
                    model.refresh()
                    snackbar.showSnackbar(resources.getQuantityString(R.plurals.saves_came, count, count))
                }
            }
        }
    }

    Page(title = stringResource(R.string.saves), onBack = model::back, snackbar = snackbar) {
        val continuedAt = game.continuedAt
        if (continuedAt != null) {
            Card {
                Row(
                    Modifier.fillMaxWidth().clickable { model.play(id, resumes = true) }.padding(14.dp, 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(14.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    GamePicture(
                        game.lastPicture,
                        game.title,
                        Modifier.width(92.dp).height(69.dp).clip(RoundedCornerShape(6.dp)),
                    )
                    Column {
                        Text(stringResource(R.string.last_place), fontWeight = FontWeight.Bold)
                        Text(savedAt(context, continuedAt), color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                }
            }
        }
        Card {
            if (slots.isEmpty()) CardRow(stringResource(R.string.no_saves))
            for (slot in slots) {
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = 16.dp, end = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
                        Text(stringResource(R.string.slot, slot.number), fontWeight = FontWeight.Bold)
                        slot.savedAt?.let {
                            Text(savedAt(context, it), color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                    IconButton(onClick = { deleting = slot.number }) {
                        Icon(Icons.Outlined.Delete, stringResource(R.string.delete_slot, slot.number))
                    }
                }
            }
        }
        Card {
            val noSaves = stringResource(R.string.no_saves)
            CardRow(
                stringResource(R.string.send_saves),
                Icons.Outlined.Share,
                onClick = {
                    scope.launch {
                        model.runEngine {
                            if (!shareSaves(context, model, id)) snackbar.showSnackbar(noSaves)
                        }
                    }
                },
            )
            CardRow(
                stringResource(R.string.bring_saves),
                Icons.Outlined.FileDownload,
                onClick = { bring.launch(arrayOf("*/*")) },
            )
        }
        Text(
            stringResource(R.string.saves_format),
            Modifier.padding(horizontal = 6.dp),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }

    deleting?.let { number ->
        Confirm(
            title = stringResource(R.string.delete_slot_title, number),
            text = stringResource(R.string.delete_slot_text),
            action = stringResource(R.string.delete),
            onConfirm = {
                deleting = null
                scope.launch {
                    model.runEngine {
                        Engine.call(
                            request("deleteSave", "folders" to folders.json(), "id" to id, "number" to number),
                        )
                    }
                    changes++
                    model.refresh()
                }
            },
            onDismiss = { deleting = null },
        )
    }
}

/** Puts all saves in a zip and offers it to other apps. False if there are none. */
private suspend fun shareSaves(context: Context, model: AppViewModel, id: String): Boolean {
    val folder = File(context.cacheDir, "share")
    // The id is a short plain name, unlike some titles.
    val zip = File(folder, "$id saves.zip")
    withContext(Dispatchers.IO) {
        folder.deleteRecursively()
        folder.mkdirs()
    }
    val count = Engine.call(
        request("exportSaves", "folders" to model.app.folders.json(), "id" to id, "path" to zip.path),
    ) as Number
    if (count.toInt() == 0) return false
    val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", zip)
    val send = Intent(Intent.ACTION_SEND)
        .setType("application/zip")
        .putExtra(Intent.EXTRA_STREAM, uri)
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    // The clip lets the chooser itself read the file.
    send.clipData = ClipData.newRawUri(zip.name, uri)
    context.startActivity(Intent.createChooser(send, null))
    return true
}

/** Copies the picked file and lets the engine take the saves in it. */
private suspend fun bringSaves(context: Context, model: AppViewModel, id: String, uri: Uri): Int {
    val copy = File(context.cacheDir, "incoming-saves")
    try {
        val name = withContext(Dispatchers.IO) {
            checkNotNull(context.contentResolver.openInputStream(uri)).use { from ->
                copy.outputStream().use { from.copyTo(it) }
            }
            displayName(context.contentResolver, uri)?.let(::safeName) ?: "saves.zip"
        }
        val count = Engine.call(
            request(
                "importSaves",
                "folders" to model.app.folders.json(),
                "id" to id,
                "path" to copy.path,
                "name" to name,
            ),
        ) as Number
        return count.toInt()
    } finally {
        copy.delete()
    }
}
