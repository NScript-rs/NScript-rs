// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.add

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.OpenDocument
import androidx.activity.result.contract.ActivityResultContracts.OpenDocumentTree
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Computer
import androidx.compose.material.icons.outlined.FolderOpen
import androidx.compose.material.icons.outlined.FolderZip
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import io.github.itscheney.nscript.AppViewModel
import io.github.itscheney.nscript.R
import io.github.itscheney.nscript.Screen
import io.github.itscheney.nscript.ui.Card
import io.github.itscheney.nscript.ui.CardRow

/** The three ways to bring a game. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AddSheet(model: AppViewModel, onDismiss: () -> Unit) {
    val importer = model.app.importer
    val folder = rememberLauncherForActivityResult(OpenDocumentTree()) { tree ->
        if (tree != null) {
            onDismiss()
            importer.fromFolder(tree)
            model.show(Screen.Copy)
        }
    }
    val archive = rememberLauncherForActivityResult(OpenDocument()) { file ->
        if (file != null) {
            onDismiss()
            importer.fromArchive(file)
            model.show(Screen.Copy)
        }
    }
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        containerColor = MaterialTheme.colorScheme.surfaceContainerLow,
    ) {
        Column(
            Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                stringResource(R.string.add_game),
                Modifier.padding(horizontal = 8.dp),
                style = MaterialTheme.typography.titleLarge,
            )
            Card {
                CardRow(
                    stringResource(R.string.choose_folder),
                    Icons.Outlined.FolderOpen,
                    text = stringResource(R.string.choose_folder_text),
                    onClick = { folder.launch(null) },
                )
                CardRow(
                    stringResource(R.string.open_archive),
                    Icons.Outlined.FolderZip,
                    text = stringResource(R.string.open_archive_text),
                    // Providers name the types of 7z and rar in too many ways to list them.
                    onClick = { archive.launch(arrayOf("*/*")) },
                )
                CardRow(
                    stringResource(R.string.from_computer),
                    Icons.Outlined.Computer,
                    text = stringResource(R.string.from_computer_text),
                    onClick = {
                        onDismiss()
                        model.show(Screen.Receive)
                    },
                )
            }
            Text(
                stringResource(R.string.copied_into_app),
                Modifier.padding(horizontal = 8.dp),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}
