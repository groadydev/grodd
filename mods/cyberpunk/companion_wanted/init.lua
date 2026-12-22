-- Desktop Companion: tells the companion about your Cyberpunk 2077 game.
-- Runs in Cyber Engine Tweaks. It only reads your wanted level, tracked job
-- and whether you are dead, and writes them to state.txt in this folder.
-- It changes nothing in the game.

local INTERVAL = 0.25 -- seconds between checks
local elapsed, last = 0, nil
local warned = {}

local function warn(what)
    if warned[what] then return end
    warned[what] = true
    print("[companion_wanted] could not read the " .. what)
end

-- The number behind the stars on the HUD.
local function hudLevel()
    local bar = Game.GetAllBlackboardDefs().UI_WantedBar
    return Game.GetBlackboardSystem():Get(bar):GetInt(bar.CurrentWantedLevel)
end

-- The police system itself, in case the HUD value cannot be read.
local function policeLevel()
    return Game.GetScriptableSystemsContainer():Get("PreventionSystem"):GetHeatStageAsInt()
end

local function wanted()
    for _, source in ipairs({ hudLevel, policeLevel }) do
        local ok, value = pcall(source)
        value = ok and tonumber(value) or nil
        if value then return math.max(0, math.min(5, math.floor(value))) end
    end
    warn("wanted level")
    return 0
end

-- The tracked entry is an objective. Its quest is a few parents up.
local function mission()
    local ok, title = pcall(function()
        local journal = Game.GetJournalManager()
        local entry = journal:GetTrackedEntry()
        for _ = 1, 6 do
            if not entry then return "" end
            if entry:IsA("gameJournalQuest") then
                local raw = entry:GetTitle(journal)
                local good, text = pcall(GetLocalizedText, raw)
                return good and text and text ~= "" and text or raw
            end
            entry = journal:GetParentEntry(entry)
        end
        return ""
    end)
    if not ok then warn("job name") end
    return ok and tostring(title or ""):gsub("%s+", " ") or ""
end

local function dead(player)
    local ok, value = pcall(function() return player:IsDead() end)
    if not ok then warn("health") end
    return ok and value == true
end

local function write(level, isDead, title)
    local text = string.format("wanted=%d\ndead=%d\nmission=%s\n", level, isDead and 1 or 0, title)
    if text == last then return end
    local file = io.open("state.txt", "w")
    if not file then return end
    file:write(text)
    file:close()
    last = text
end

registerForEvent("onInit", function()
    write(0, false, "")
    -- The game may stop calling onUpdate on the death screen, so catch the
    -- moment itself as well.
    pcall(ObserveAfter, "PlayerPuppet", "OnDeath", function() write(0, true, "") end)
    print("[companion_wanted] ready")
end)

registerForEvent("onUpdate", function(delta)
    elapsed = elapsed + delta
    if elapsed < INTERVAL then return end
    elapsed = 0
    local player = Game.GetPlayer()
    if not player then return write(0, false, "") end -- main menu or loading
    write(wanted(), dead(player), mission())
end)

registerForEvent("onShutdown", function() write(0, false, "") end)
