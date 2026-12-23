-- SPDX-License-Identifier: GPL-2.0-or-later
--
-- Parts of the Lua side that need no engine, and safe replacements for the libraries that reach
-- the computer. Files go through the engine, which keeps games inside their own folders.

local read_file, write_file, ask, convert = ...

-- Compiled chunks can break the interpreter, so only source text is accepted.
local real_loadstring, real_load = loadstring, load
local function check(chunk)
    if type(chunk) == "string" and chunk:byte(1) == 27 then
        error("compiled Lua scripts are not supported", 3)
    end
end
function loadstring(chunk, name)
    check(chunk)
    return real_loadstring(chunk, name)
end
function load(source, name)
    local parts = {}
    while true do
        local part = source()
        if not part or part == "" then break end
        parts[#parts + 1] = part
    end
    return loadstring(table.concat(parts), name or "=(load)")
end
function loadfile(name)
    local text = read_file(name, true)
    if not text then return nil, "cannot open " .. tostring(name) end
    return loadstring(text, "@" .. name)
end
function dofile(name)
    local chunk, message = loadfile(name)
    if not chunk then error(message, 2) end
    return chunk()
end
function NL_dofile(name)
    dofile(name)
end

-- `os` without the functions that change the computer.
os = {
    clock = os.clock,
    date = os.date,
    difftime = os.difftime,
    time = os.time,
    getenv = function() return nil end,
    setlocale = function() return "C" end,
    remove = function(name) return nil, tostring(name) .. ": not supported" end,
    rename = function(name) return nil, tostring(name) .. ": not supported" end,
}

-- `io` with whole files. What a script writes is stored when it closes the file.
local File = {}
File.__index = File

local function read_line(file)
    if file.pos > #file.data then return nil end
    local stop = file.data:find("\n", file.pos, true) or #file.data + 1
    local line = file.data:sub(file.pos, stop - 1)
    file.pos = stop + 1
    if file.is_text then line = line:gsub("\r$", "") end
    return line
end

function File:read(...)
    local formats = { ... }
    if #formats == 0 then formats[1] = "*l" end
    local results = {}
    for i, format in ipairs(formats) do
        local value
        if type(format) == "number" then
            if format == 0 then
                value = self.pos <= #self.data and "" or nil
            elseif self.pos <= #self.data then
                value = self.data:sub(self.pos, self.pos + format - 1)
                self.pos = self.pos + format
            end
        elseif format:find("a", 1, true) then
            value = self.data:sub(self.pos)
            self.pos = #self.data + 1
        elseif format:find("n", 1, true) then
            local start, stop = self.data:find("^%s*[%w%.%+%-]+", self.pos)
            if start then
                value = tonumber(self.data:sub(start, stop))
                self.pos = stop + 1
            end
        else
            value = read_line(self)
        end
        results[i] = value
        if value == nil then break end
    end
    return unpack(results, 1, #formats)
end

function File:lines()
    return function() return read_line(self) end
end

function File:write(...)
    for _, part in ipairs({ ... }) do
        part = tostring(part)
        -- Written behind the end of what is there, or over it.
        self.data = self.data:sub(1, self.pos - 1) .. part .. self.data:sub(self.pos + #part)
        self.pos = self.pos + #part
    end
    self.changed = true
    return true
end

function File:seek(from, offset)
    local base = { set = 0, cur = self.pos - 1, ["end"] = #self.data }
    local target = base[from or "cur"] + (offset or 0)
    if target < 0 then return nil, "invalid position" end
    self.pos = math.min(target, #self.data) + 1
    return self.pos - 1
end

function File:flush()
    if self.changed then
        self.changed = false
        write_file(self.name, self.data)
    end
    return true
end

function File:close()
    self:flush()
    self.closed = true
    return true
end

function File:setvbuf() return true end

local output = setmetatable({ data = "", pos = 1, name = "" }, File)
function output:flush() return true end
function output:write() return true end

io = { stdout = output, stderr = output }
function io.open(name, mode)
    mode = mode or "r"
    local data = ""
    if not mode:find("w", 1, true) then
        data = read_file(name, false)
        if not data and not mode:find("a", 1, true) then
            return nil, tostring(name) .. ": No such file or directory", 2
        end
        data = data or ""
    end
    local file = { data = data, pos = 1, name = name, is_text = not mode:find("b", 1, true) }
    if mode:find("a", 1, true) then file.pos = #data + 1 end
    file.changed = mode:find("w", 1, true) and true or false
    return setmetatable(file, File)
end
function io.lines(name)
    local file, message = io.open(name)
    if not file then error(message, 2) end
    return file:lines()
end
function io.close(file) return (file or output):close() end
function io.write() return true end
function io.type(file)
    if getmetatable(file) ~= File then return nil end
    return file.closed and "closed file" or "file"
end
function print() end

package.loadlib = nil
package.cpath = ""
package.path = "?.lua"
package.loaders = {
    package.loaders[1],
    function(name)
        local chunk, message = loadfile(name:gsub("%.", "\\") .. ".lua")
        return chunk or "\n\t" .. message
    end,
}

-- Modules that come with ONScripter.
nsutf_from_ansi = function(text) return convert(text, true) end
nsutf_to_ansi = function(text) return convert(text, false) end
nsutf = {
    nsutf_from_ansi = nsutf_from_ansi,
    nsutf_to_ansi = nsutf_to_ansi,
    from_ansi = nsutf_from_ansi,
    to_ansi = nsutf_to_ansi,
}
dpshadow_make = function() end
dpshadow_merge = function() end
dpshadow = { dpshadow_make = dpshadow_make, dpshadow_merge = dpshadow_merge }
package.loaded.nsutf = nsutf
package.loaded.dpshadow = dpshadow

function NSLinear(x0, y0, x1, y1, x)
    return y0 + (y1 - y0) * (x - x0) / (x1 - x0)
end

-- Natural cubic splines: the second derivatives at the points, from the usual three-term
-- equations.
local splines = {}
function NSDefSpline(number, xs, ys)
    local n = #xs
    if n < 3 or #ys < n then error("NSDefSpline needs three points or more", 2) end
    local second, rest = { 0 }, { 0 }
    for i = 2, n - 1 do
        local before, after = xs[i] - xs[i - 1], xs[i + 1] - xs[i]
        local share = before / (before + after)
        local p = share * second[i - 1] + 2
        local bend = (ys[i + 1] - ys[i]) / after - (ys[i] - ys[i - 1]) / before
        second[i] = (share - 1) / p
        rest[i] = (6 * bend / (before + after) - share * rest[i - 1]) / p
    end
    second[n] = 0
    for i = n - 1, 1, -1 do
        second[i] = second[i] * second[i + 1] + rest[i]
    end
    local x, y = {}, {}
    for i = 1, n do x[i], y[i] = xs[i], ys[i] end
    splines[number] = { x = x, y = y, second = second }
end

function NSSpline(number, x)
    local s = splines[number]
    if not s then error("NSSpline: nothing defined as " .. tostring(number), 2) end
    local i = 1
    while i < #s.x - 1 and x > s.x[i + 1] do i = i + 1 end
    local width = s.x[i + 1] - s.x[i]
    local a, b = (s.x[i + 1] - x) / width, (x - s.x[i]) / width
    return a * s.y[i] + b * s.y[i + 1]
        + ((a ^ 3 - a) * s.second[i] + (b ^ 3 - b) * s.second[i + 1]) * width ^ 2 / 6
end

-- Everything else is up to the engine.
for _, name in ipairs({
    "NSPopInt", "NSPopIntRef", "NSPopStr", "NSPopStrRef", "NSPopLabel", "NSPopID", "NSPopComma",
    "NSCheckComma", "NSSetIntValue", "NSSetStrValue", "NSGetIntValue", "NSGetStrValue", "NSExec",
    "NSGoto", "NSGosub", "NSReturn", "NSDoEvents", "NSOkBox", "NSYesNoBox", "NSLuaAnimationInterval",
    "NSLuaAnimationMode", "NSTimer", "NSEnd", "NSClick", "NSGetWindowSize", "NSGetSkip",
    "NSGetMouse", "NSGetClick", "NSGetKey", "NSSleep", "NSSystemCall", "NSGetFileInfo",
    "NSExecAnimation", "NSInvalidate", "NSUpdate",
    "NSSpLoad", "NSSpMove", "NSSpClear", "NSSpVisible", "NSSpGetInfo", "NSSpCell", "NSSpGetPos",
    "NSSp2Load", "NSSp2Move", "NSSp2Clear", "NSSp2Visible", "NSSp2GetInfo", "NSSp2GetPos",
    "NSOggLoad", "NSOggPlay", "NSOggPlay2", "NSOggClose", "NSOggVolume", "NSOggIsPlaying",
    "NSOggFade",
    "NSDClear", "NSDFill", "NSDLoad", "NSDDelete", "NSDGetSize", "NSDBlt", "NSDSp", "NSDSpAdd",
    "NSDSp2", "NSDSp2Add", "NSDPresent", "NSDPresentRect", "NSDCopyToBg", "NSDOffMode",
    "NSDTransition", "NSDTransitionF", "NSDDLL", "NSDCall", "NSDSetSprite",
}) do
    _G[name] = function(...) return ask(name, ...) end
end
