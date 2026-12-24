// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript

import android.app.Application
import android.content.res.Configuration
import io.github.itscheney.nscript.add.Importer
import io.github.itscheney.nscript.engine.Engine
import io.github.itscheney.nscript.engine.Folders
import io.github.itscheney.nscript.engine.installShared
import io.github.itscheney.nscript.engine.request
import io.github.itscheney.nscript.settings.Preferences
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.async

/** What lives as long as the process: folders, settings and a copy that is under way. */
class NScriptApp : Application() {
    val scope: CoroutineScope = MainScope()
    lateinit var folders: Folders
        private set
    lateinit var preferences: Preferences
        private set
    lateinit var importer: Importer
        private set

    /** Done when the engine may be used. */
    lateinit var ready: Deferred<Unit>
        private set

    override fun onCreate() {
        super.onCreate()
        Native.init(this)
        chooseLanguage()
        folders = Folders(this)
        preferences = Preferences(this)
        importer = Importer(this)
        // Once per process: tidying later could delete a copy that is under way.
        ready = scope.async(Dispatchers.IO) {
            installShared(this@NScriptApp, folders)
            Engine.callNow(request("tidy", "folders" to folders.json()))
            Unit
        }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        chooseLanguage()
    }

    /** The engine writes its messages in the language of the app. */
    private fun chooseLanguage() {
        Engine.callNow(request("language", "code" to getString(R.string.language_code)))
    }
}
