// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.add

import android.text.format.Formatter
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import io.github.itscheney.nscript.AppViewModel
import io.github.itscheney.nscript.R
import io.github.itscheney.nscript.Screen
import io.github.itscheney.nscript.ui.Page

/** How far the copy of a new game is. */
@Composable
fun CopyScreen(model: AppViewModel) {
    val importer = model.app.importer
    val task = importer.task
    val context = LocalContext.current

    // A long copy should not stop because the phone went to sleep.
    val view = LocalView.current
    DisposableEffect(view) {
        view.keepScreenOn = true
        onDispose { view.keepScreenOn = false }
    }
    LaunchedEffect(task?.id) {
        val id = task?.id
        if (id != null) {
            importer.dismiss()
            model.refresh()
            model.replace(Screen.Check(id))
        }
    }
    if (task == null) return

    val stop = {
        importer.dismiss()
        model.back()
    }
    Page(
        title = stringResource(R.string.add_game),
        onBack = model::back,
        bottom = {
            OutlinedButton(
                onClick = stop,
                modifier = Modifier.navigationBarsPadding().padding(16.dp).fillMaxWidth().heightIn(min = 52.dp),
            ) {
                Text(stringResource(if (task.error == null) R.string.stop_copying else R.string.close))
            }
        },
    ) {
        Column {
            Text(
                task.name.ifEmpty { stringResource(R.string.preparing) },
                style = MaterialTheme.typography.headlineMedium,
                fontWeight = FontWeight.Bold,
            )
            Text(
                task.error ?: stringResource(R.string.copying_note),
                color = if (task.error == null) {
                    MaterialTheme.colorScheme.onSurfaceVariant
                } else {
                    MaterialTheme.colorScheme.error
                },
            )
        }
        if (task.error != null) return@Page
        val label = stringResource(R.string.copied_label)
        val bar = Modifier.fillMaxWidth().semantics { contentDescription = label }
        if (task.total > 0) {
            val part = task.done.toFloat() / task.total
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                LinearProgressIndicator(progress = { part }, modifier = bar)
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    Text(
                        stringResource(
                            R.string.progress_of,
                            Formatter.formatShortFileSize(context, task.done),
                            Formatter.formatShortFileSize(context, task.total),
                        ),
                    )
                    Text(stringResource(R.string.percent, (part * 100).toInt()))
                }
            }
        } else {
            LinearProgressIndicator(bar)
        }
        Text(
            stringResource(R.string.copy_footnote),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
