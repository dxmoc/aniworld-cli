-- Anime4K switcher, loaded by aniworld-cli with --scripts-append.
-- Ctrl+a lists the presets (mpv 0.39+; older mpv cycles through them),
-- Ctrl+1..6 pick modes A, B, C, AA, BB, CA, Ctrl+0 turns the shaders off.
-- Bindings are not forced, so keys in the user's own input.conf win; rebind
-- with e.g. "Alt+a script-binding aniworld_anime4k/menu".
-- The pick is written to the state file; aniworld-cli starts the next episode with it.

local mp = require "mp"
local options = require "mp.options"
local utils = require "mp.utils"

local opts = { dir = "", state = "", active = "off" }
options.read_options(opts, "aniworld_anime4k")

local presets, index = {}, {}
local fh = io.open(utils.join_path(opts.dir, "presets.json"), "r")
if fh then
    presets = utils.parse_json(fh:read("*a")) or {}
    fh:close()
end
for i, preset in ipairs(presets) do
    index[preset.id] = i
end
local active = index[opts.active] and opts.active or "off"
if active == "off" and #mp.get_property_native("glsl-shaders", {}) > 0 then
    active = "" -- shaders from the user's own mpv config: none of ours is active
end

-- glsl-shaders only run on mpv's GPU outputs. Without a usable GPU (a VM, a
-- software renderer) mpv falls back to wlshm, x11 or sdl, where they do nothing.
local function no_gpu_note()
    local vo = mp.get_property("current-vo")
    if not vo or vo == "gpu" or vo == "gpu-next" or active == "off" or active == "" then
        return ""
    end
    mp.msg.warn("Anime4K has no effect: mpv draws without a GPU (vo=" .. vo .. ")")
    return "\n(no effect here: mpv draws without a GPU, vo=" .. vo .. ")"
end

local function apply(id)
    local preset = presets[index[id]]
    if not preset then
        return
    end
    local paths = {}
    for _, name in ipairs(preset.shaders) do
        paths[#paths + 1] = utils.join_path(opts.dir, name)
    end
    mp.set_property_native("glsl-shaders", paths)
    active = id
    local note = no_gpu_note()
    local out = io.open(opts.state, "w")
    if out then
        out:write(id, "\n")
        out:close()
    else
        note = note .. "\n(could not save it for the next episode)"
    end
    mp.osd_message(preset.label .. note)
end

-- A remembered preset that cannot run should say so once the video output is up.
mp.observe_property("current-vo", "string", function()
    local note = no_gpu_note()
    if note ~= "" then
        mp.osd_message(presets[index[active]].label .. note, 5)
    end
end)

local ok, input = pcall(require, "mp.input")

local function menu()
    if #presets == 0 then
        return
    end
    if not (ok and input.select) then
        -- mpv before 0.39 has no select list: step to the next preset.
        return apply(presets[(index[active] or 1) % #presets + 1].id)
    end
    local items = {}
    for i, preset in ipairs(presets) do
        items[i] = (preset.id == active and "● " or "○ ") .. preset.label
    end
    input.select({
        prompt = "Anime4K:",
        items = items,
        default_item = index[active],
        submit = function(i)
            apply(presets[i].id)
        end,
    })
end

mp.add_key_binding("Ctrl+a", "menu", menu)
mp.add_key_binding("Ctrl+0", "off", function()
    apply("off")
end)
for n, mode in ipairs({ "a", "b", "c", "aa", "bb", "ca" }) do
    mp.add_key_binding("Ctrl+" .. n, mode, function()
        apply(mode .. (active:find("%-hq$") and "-hq" or "-fast"))
    end)
end
