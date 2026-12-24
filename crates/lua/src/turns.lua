-- SPDX-License-Identifier: GPL-2.0-or-later
--
-- For Lua without a thread of its own: a request to the engine leaves the running coroutine with
-- a yield, and its answer comes back from there. Lua 5.1 cannot yield out of a function that is
-- written in C, so those that call functions of the script are written in Lua here.
--
-- Returns what prelude.lua gets as `read_file`, `write_file` and `ask`.

local protect, is_over, check_time = ...

local create, resume, yield = coroutine.create, coroutine.resume, coroutine.yield
local running, status = coroutine.running, coroutine.status
local error, rawequal, select, tostring, type = error, rawequal, select, tostring, type

-- The first value of every yield that is meant for the engine. Scripts never see it.
local REQUEST = {}

-- The coroutine that a script sees as the running one. `pcall` uses others inside it.
local seen_as = setmetatable({}, { __mode = "kv" })
-- Coroutines of scripts that wait for the engine. To scripts they are not suspended.
local asking = setmetatable({}, { __mode = "k" })
local steps = 0

-- Lua itself limits how many coroutines can be inside each other.
local function enter(co, ...)
    -- Short coroutines may never do enough for the hook that looks at the time.
    steps = (steps + 1) % 64
    if steps == 0 then check_time() end
    return resume(co, ...)
end

local function answer(ok, ...)
    if not ok then error((...), 0) end
    return ...
end
local function ask(name, ...)
    return answer(yield(REQUEST, name, ...))
end

-- A script that ran out of time may not catch that error.
local function pass_if_over(message)
    if is_over() then error(message, 0) end
end

local pcall
local function run(f, ...)
    return f(...)
end

-- What a protected call returns, or yields on its way to an outer coroutine.
local function protected(co, handler, ok, ...)
    if not ok then
        pass_if_over((...))
        if not handler then return false, (...) end
        return false, (select(2, pcall(handler, (...))))
    end
    if status(co) == "suspended" then
        return protected(co, handler, enter(co, yield(...)))
    end
    return true, ...
end
local function call(handler, f, ...)
    local co = create(run)
    seen_as[co] = seen_as[running()]
    return protected(co, handler, enter(co, f, ...))
end
function pcall(...)
    if select("#", ...) == 0 then error("bad argument #1 to 'pcall' (value expected)", 2) end
    return call(nil, ...)
end
_G.pcall = pcall
function xpcall(f, handler, ...)
    return call(handler, f, ...)
end

-- Coroutines of scripts. Requests go through them to the outside.
local function answered(co, ...)
    asking[co] = nil
    return enter(co, ...)
end
local function resumed(co, ok, ...)
    if not ok then
        pass_if_over((...))
        return false, ...
    end
    if rawequal((...), REQUEST) then
        asking[co] = true
        return resumed(co, answered(co, yield(...)))
    end
    return true, ...
end
function coroutine.create(f)
    local co = create(f)
    seen_as[co] = co
    return co
end
function coroutine.resume(co, ...)
    if asking[co] then return false, "cannot resume normal coroutine" end
    -- Everything else that is not suspended gives its error here.
    if type(co) ~= "thread" or status(co) ~= "suspended" then return resume(co) end
    return resumed(co, enter(co, ...))
end
function coroutine.yield(...)
    if not seen_as[running()] then error("attempt to yield from outside a coroutine", 2) end
    return yield(...)
end
function coroutine.running()
    return seen_as[running()]
end
function coroutine.status(co)
    if co ~= nil and co == seen_as[running()] then return "running" end
    return asking[co] and "normal" or status(co)
end

local new, continue = coroutine.create, coroutine.resume
local function unwrap(ok, ...)
    -- With the position of the caller, as Lua does it.
    if not ok then error((...), 3) end
    return ...
end
function coroutine.wrap(f)
    local co = new(f)
    return function(...)
        return unwrap(continue(co, ...))
    end
end

local package, loaded = package, package.loaded
-- Not a table, because `module` would take that for the module.
local function LOADING() end
function require(name)
    if type(name) ~= "string" then
        error("bad argument #1 to 'require' (string expected, got " .. type(name) .. ")", 2)
    end
    if rawequal(loaded[name], LOADING) then
        error("loop or previous error loading module '" .. name .. "'", 2)
    end
    if loaded[name] then return loaded[name] end
    local messages = ""
    local loader
    for i = 1, #package.loaders do
        local found = package.loaders[i](name)
        if type(found) == "function" then
            loader = found
            break
        elseif type(found) == "string" then
            messages = messages .. found
        end
    end
    if not loader then error("module '" .. name .. "' not found:" .. messages, 2) end
    loaded[name] = LOADING
    local value = loader(name)
    if value ~= nil then
        loaded[name] = value
    elseif rawequal(loaded[name], LOADING) then
        loaded[name] = true
    end
    return loaded[name]
end

local function read_file(name, is_script)
    if type(name) == "number" then name = tostring(name) end
    if type(name) ~= "string" then error("the name of a file is missing", 0) end
    local data = ask("read", name)
    if type(data) ~= "string" then return nil end
    return is_script and protect(data) or data
end
local function write_file(...)
    return ask("write", ...)
end

return read_file, write_file, ask
