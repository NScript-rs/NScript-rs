// SPDX-License-Identifier: GPL-2.0-or-later
package io.github.itscheney.nscript.engine

import io.github.itscheney.nscript.Native
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject

/** What the engine said when a request failed. */
class EngineException(message: String) : Exception(message)

/** A request: the name of the call and its arguments. Arguments that are null are left out. */
fun request(call: String, vararg arguments: Pair<String, Any?>): JSONObject {
    val json = JSONObject().put("call", call)
    for ((name, value) in arguments) if (value != null) json.put(name, value)
    return json
}

/** The `ok` of an answer. */
fun answerOf(text: String): Any {
    val answer = JSONObject(text)
    if (answer.has("error")) throw EngineException(answer.getString("error"))
    return answer.get("ok")
}

object Engine {
    /** Every call can wait for the disk, so it is made away from the main thread. */
    suspend fun call(request: JSONObject): Any = withContext(Dispatchers.IO) { callNow(request) }

    /** For the few places that are already on another thread. */
    fun callNow(request: JSONObject): Any = answerOf(Native.call(request.toString()))
}
