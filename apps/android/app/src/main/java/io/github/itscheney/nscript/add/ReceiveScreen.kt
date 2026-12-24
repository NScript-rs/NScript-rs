// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.add

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import io.github.itscheney.nscript.AppViewModel
import io.github.itscheney.nscript.R
import io.github.itscheney.nscript.Screen
import io.github.itscheney.nscript.engine.Engine
import io.github.itscheney.nscript.engine.ReceiverState
import io.github.itscheney.nscript.engine.request
import io.github.itscheney.nscript.ui.Card
import io.github.itscheney.nscript.ui.CardRow
import io.github.itscheney.nscript.ui.Page
import io.github.itscheney.nscript.ui.SectionTitle
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** Shows the address at which a browser can send games. The server runs only while this shows. */
@Composable
fun ReceiveScreen(model: AppViewModel) {
    var state by remember { mutableStateOf<ReceiverState?>(null) }
    val view = LocalView.current
    DisposableEffect(view) {
        view.keepScreenOn = true
        onDispose { view.keepScreenOn = false }
    }
    LaunchedEffect(Unit) {
        model.runEngine {
            model.app.ready.await()
            try {
                var answer = Engine.call(request("startReceiver", "folders" to model.app.folders.json()))
                while (true) {
                    val next = ReceiverState.of(answer as JSONObject)
                    if (next.games != state?.games) model.refresh()
                    state = next
                    delay(500)
                    answer = Engine.call(request("receiverState"))
                }
            } finally {
                withContext(NonCancellable) { Engine.call(request("stopReceiver")) }
            }
        }
    }

    Page(title = stringResource(R.string.from_computer), onBack = model::back) {
        model.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        val now = state ?: return@Page
        val address = now.address
        if (address == null) {
            Text(stringResource(R.string.no_network))
        } else {
            Text(stringResource(R.string.receive_hint))
            SelectionContainer {
                Text(address, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
            }
        }
        Text(
            stringResource(
                when {
                    now.isReceiving -> R.string.receive_receiving
                    now.isConnected -> R.string.receive_connected
                    else -> R.string.receive_waiting
                },
            ),
            color = MaterialTheme.colorScheme.primary,
        )
        if (now.isReceiving) {
            val bar = Modifier.fillMaxWidth()
            if (now.total > 0) {
                LinearProgressIndicator(progress = { now.done.toFloat() / now.total }, modifier = bar)
            } else {
                LinearProgressIndicator(bar)
            }
            Text(now.file, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        now.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        Text(stringResource(R.string.receive_stay), color = MaterialTheme.colorScheme.onSurfaceVariant)
        if (now.games.isNotEmpty()) {
            SectionTitle(stringResource(R.string.received))
            Card {
                for (id in now.games) {
                    CardRow(id, Icons.Outlined.Check, onClick = { model.show(Screen.Check(id)) })
                }
            }
        }
    }
}
