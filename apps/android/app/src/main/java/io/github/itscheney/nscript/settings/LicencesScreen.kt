// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.settings

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import io.github.itscheney.nscript.AppViewModel
import io.github.itscheney.nscript.R
import io.github.itscheney.nscript.ui.Page
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** The licence texts of the bundled fonts, which go where the fonts go. */
@Composable
fun LicencesScreen(model: AppViewModel) {
    val assets = LocalContext.current.assets
    val texts by produceState(emptyList<String>()) {
        value = withContext(Dispatchers.IO) {
            listOf("BIZUDGothic-OFL.txt", "NotoSansSC-OFL.txt").map { name ->
                assets.open("shared/$name").bufferedReader().use { it.readText() }
            }
        }
    }
    Page(title = stringResource(R.string.font_licences), onBack = model::back) {
        Text(stringResource(R.string.about_fonts))
        for (text in texts) Text(text, style = MaterialTheme.typography.bodySmall)
    }
}
