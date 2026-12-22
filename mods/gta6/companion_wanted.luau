-- Desktop Companion: tells the companion about your GTA 6 game.
-- Runs in VODKA through VISE. It only reads your wanted level, current mission,
-- Criminal Profile and whether you are dead. It writes them to vise.log, because scripts there
-- cannot write files of their own.

local INTERVAL = 0.25 -- seconds between checks
local REPEAT = 15 -- seconds between reminders, so the log's tail always has one
local elapsed, quiet, last = 0, 0, ""
local titles: { [number]: string }? = nil
local noted: { [string]: boolean } = {}

local function note(text: string)
    if noted[text] then return end
    noted[text] = true
    vise.log("companion: " .. text)
end

local function report(level: number, dead: boolean, profile: number?, mission: string)
    local line = string.format(
        "companion_wanted=%d dead=%d profile=%s mission=%s",
        level,
        if dead then 1 else 0,
        if profile then tostring(profile) else "-",
        mission
    )
    if line == last and quiet < REPEAT then return end
    vise.log(line)
    last = line
    quiet = 0
end

-- Mission titles by story node, from VISE's own list.
local function load_titles(): { [number]: string }
    local found: { [number]: string } = {}
    local count = 0
    local ok, list = pcall(vise.story.list_missions)
    if ok and type(list) == "table" then
        for _, m in list do
            if type(m) == "table" and type(m.node) == "number" and type(m.title) == "string" and m.title ~= "" then
                found[m.node] = m.title
                count += 1
            end
        end
    end
    note(if ok then string.format("%d mission titles", count) else "no mission list: " .. tostring(list))
    return found
end

local function read_mission(): string
    if type(vise.story) ~= "table" then return "" end
    local ok_on, on = pcall(vise.story.is_mission_active)
    if ok_on and on == false then return "" end
    if titles == nil then titles = load_titles() end
    local ok_n, n = pcall(vise.story.flow_active_count)
    if not ok_n or type(n) ~= "number" then
        note("no active story nodes: " .. tostring(n))
        return ""
    end
    for i = 0, math.min(n, 64) do -- covers counting from 0 or from 1
        local ok, node = pcall(vise.story.flow_active_node, i)
        local title = if ok and type(node) == "number" then (titles :: any)[node] else nil
        if title then return (string.gsub(title, "%s+", " ")) end
    end
    if ok_on and on == true then note(string.format("a mission is active but has no title (%d nodes)", n)) end
    return ""
end

-- The Criminal Profile of whoever you play, from 0 (Professional) to
-- 4 (Irredeemable). The rules are the ones VODKA's own menu uses.
local TIERS: { [number]: number } = { [7] = 0, [5] = 1, [4] = 2, [2] = 3 }
local PROTAGONISTS: { [number]: boolean } = { [0x072B3FF4] = true, [0xD058819F] = true } -- Jason, Lucia

local function read_profile(): number?
    local ok_who, who = pcall(vise.native.call, "PLAYER::_GET_PLAYER_CHARACTER_HASH", "i32->u32", 0)
    if not ok_who or not PROTAGONISTS[who] then return nil end
    local ok_c, condition = pcall(vise.native.call, "PLAYER::_GET_STORY_CHARACTER_TEMPERAMENT_CONDITION", "u32->i32", who)
    if ok_c and condition == 3 then return 4 end
    local ok_l, level = pcall(vise.native.call, "PLAYER::_GET_STORY_CHARACTER_TEMPERAMENT_LEVEL", "u32->i32", who)
    if ok_l and TIERS[level] then return TIERS[level] end
    local ok_v, score = pcall(vise.native.call, "PLAYER::_GET_STORY_CHARACTER_TEMPERAMENT_VALUE", "u32->f32", who)
    if not ok_v or type(score) ~= "number" or score ~= score then
        note("no criminal profile: " .. tostring(score))
        return nil
    end
    note("criminal profile taken from the score, level was " .. tostring(level))
    return if score > -11 then 0 elseif score > -41 then 1 elseif score > -71 then 2 else 3
end

local function read()
    if not vise.native.available() then return end
    local ok_ped, ped = pcall(vise.native.call, "PLAYER::PLAYER_PED_ID", "->h")
    if not ok_ped or not vise.native.handle_valid(ped) then return end
    local ok, level = pcall(vise.native.call, "PLAYER::GET_PLAYER_WANTED_LEVEL", "h->i32", ped)
    if not ok or type(level) ~= "number" then return end
    local ok_dead, dead = pcall(vise.native.call, "ENTITY::IS_ENTITY_DEAD", "h->b", ped)
    report(math.clamp(math.floor(level), 0, 6), ok_dead and dead == true, read_profile(), read_mission())
end

report(0, false, nil, "")

vise.on_tick(function(dt: number)
    elapsed += dt
    quiet += dt
    if elapsed < INTERVAL then return end
    elapsed = 0
    read()
end)

vise.on_unload(function()
    report(0, false, nil, "")
end)
