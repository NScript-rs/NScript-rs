// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.play

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.flow.first

/** Older text or the log, newest at the bottom and in view, to read and to copy. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TextSheet(parts: List<String>, empty: String, onDismiss: () -> Unit) {
    val scroll = rememberScrollState()
    LaunchedEffect(parts) {
        // The end is known once the text has been measured.
        snapshotFlow { scroll.maxValue }.first { it != Int.MAX_VALUE && it > 0 }
        scroll.scrollTo(scroll.maxValue)
    }
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
    ) {
        SelectionContainer {
            Column(
                Modifier.fillMaxWidth().verticalScroll(scroll).padding(horizontal = 22.dp, vertical = 12.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                if (parts.isEmpty()) Text(empty)
                for (part in parts) Text(part)
            }
        }
    }
}
