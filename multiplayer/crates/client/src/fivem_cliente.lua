-- multiSIX: funções do FiveM no cliente, feitas em cima do que o multiSIX já mede no GTA VI.
-- Regra: nada de nativa nova sem medir. O que não tem como fazer ainda avisa uma vez no log e devolve nil.
-- Carro: só o carro em que você está (handle CUR) e o mais perto de você (handle NEAR).
local _log = print
local CUR, NEAR = 0x7E000001, 0x7E000002
local nearR = 8.0
local warned = {}
local function warn(n, why)
  if warned[n] then return end
  warned[n] = true
  _log(('^3[multiSIX] %s: %s^0'):format(n, why or 'ainda não existe no multiSIX (lista em docs/BASES-FIVEM.md)'))
end
local me = function() return PlayerPedId() end

local function veh(h)
  if h == CUR then return SixmGetVehicle(), 'current' end
  if h == NEAR then return SixmGetNearbyVehicle(nearR), 'nearby' end
  return nil
end

-- ---------------------------------------------------------------- jogador / ped
function GetVehiclePedIsIn(ped, last) if ped ~= me() then return 0 end return SixmGetVehicle() and CUR or 0 end
GetVehiclePedIsUsing = GetVehiclePedIsIn
function IsPedInAnyVehicle(ped) return ped == me() and SixmGetVehicle() ~= nil end
function IsPedSittingInAnyVehicle(ped) return IsPedInAnyVehicle(ped) end
function IsPedInVehicle(ped, v) return ped == me() and v == CUR and SixmGetVehicle() ~= nil end
-- v189: com vida_escala_gta5 = 1 a vida segue o padrão GTA V/FiveM: vivo = 100 + vida/2 (101..200), morto = 0.
local function _vgta5() return __vida_gta5 and __vida_gta5() == true end
function GetEntityHealth(e)
  -- outro ped (boneco/jogador): a vida dele não é lida aqui; no padrão GTA V devolve "vivo e cheio" (200),
  -- senão os scripts acham que todo boneco está morto
  if e ~= me() then
    -- v192: outro jogador/bot: a vida que o servidor mandou (Vitals); sem ela, "vivo e cheio" no padrão GTA V
    local vh, _, vm = __vitais(tonumber(e) or -1)
    if vh == nil then return _vgta5() and 200 or 0 end
    if vm == true or vh <= 0 then return 0 end
    if _vgta5() then return math.min(200, 101 + math.ceil(math.min(vh, 200) * 99 / 200)) end
    return math.min(vh, 200)
  end
  local h, dead = SixmGetHealth()
  h = h or 200
  if _vgta5() then
    if dead == true or h <= 0 then return 0 end
    -- vivo sempre > 101 (os scripts FiveM tratam "<= 101" como morto): 1 -> 102, 100 -> 151, 200 -> 200
    return math.min(200, 101 + math.ceil(h * 99 / 200))
  end
  return h
end
function GetEntityMaxHealth(e) return 200 end
function GetPedMaxHealth(e) return 200 end
function SetEntityHealth(e, h)
  if e ~= me() then return warn('SetEntityHealth', 'só no seu personagem') end
  local cur = SixmGetHealth()
  local alvo = tonumber(h)
  if cur and alvo then
    if _vgta5() then alvo = alvo <= 101 and 0 or math.min(200, math.floor((alvo - 101) * 200 / 99 + 0.5)) end
    SixmDamage(cur - alvo)
  end
end
function IsEntityDead(e)
  if e == me() then local _, dead = SixmGetHealth() return dead == true end
  local _, _, vm = __vitais(tonumber(e) or -1)
  return vm == true
end
IsPedDeadOrDying = function(e) return IsEntityDead(e) end
IsPedFatallyInjured = IsPedDeadOrDying
function GetEntitySpeed(e)
  if e == me() or e == CUR then local h = SixmGetHudInfo() return h and h.kmh and h.kmh / 3.6 or 0.0 end
  return 0.0
end
function IsPedSwimming(e) local h = e == me() and SixmGetHudInfo() return h and h.submerso == true or false end
IsPedSwimmingUnderWater = IsPedSwimming
function IsPedOnFoot(e) return e == me() and SixmGetVehicle() == nil end

-- ---------------------------------------------------------------- carros
local oldExists = DoesEntityExist
function DoesEntityExist(e) if e == CUR or e == NEAR then return veh(e) ~= nil end return oldExists(e) end
function IsEntityAVehicle(e) return (e == CUR or e == NEAR) and veh(e) ~= nil end
function IsEntityAPed(e) return oldExists(e) and e ~= CUR and e ~= NEAR end
function GetClosestVehicle(x, y, z, r)
  if type(x) == 'table' then x, y, z, r = x.x, x.y, x.z, y end
  nearR = math.max(1.0, math.min(tonumber(r) or 8.0, 30.0))
  return SixmGetNearbyVehicle(nearR) and NEAR or 0
end
function GetPedInVehicleSeat(v, seat)
  local t = veh(v)
  if v == CUR and t and t.driver and (seat == -1 or seat == nil) then return me() end
  return 0
end
function GetLastPedInVehicleSeat(v, seat) return GetPedInVehicleSeat(v, seat) end
function IsVehicleSeatFree(v, seat) return GetPedInVehicleSeat(v, seat) == 0 end
local oldModel = GetEntityModel
function GetEntityModel(e)
  local t = veh(e)
  if t then return t.model end
  if oldModel then return oldModel(e) end
  return 0
end
function GetDisplayNameFromVehicleModel(m) local t = SixmGetVehicle() or SixmGetNearbyVehicle(nearR) return t and t.modelName or 'CARNOTFOUND' end
function SetVehicleDoorsLocked(v, n) local _, alvo = veh(v) if alvo then return SixmSetVehicleDoorsLocked(alvo, n) end end
function SetVehicleDoorsLockedForAllPlayers(v, on) local _, alvo = veh(v) if alvo then return SixmSetVehicleDoorsLocked(alvo, on and 2 or 1) end end
function GetVehicleDoorLockStatus(v) local t = veh(v) return t and t.lockStatus or 0 end
function SetVehicleEngineOn(v, on) if v == CUR then return SixmSetVehicleEngine(on and true or false) end warn('SetVehicleEngineOn', 'só no carro em que você está') end
function GetIsVehicleEngineRunning(v) local t = veh(v) return t and t.engineOn == true or false end
function SetVehicleUndriveable(v, on) if v == CUR and on then SixmSetVehicleEngine(false) end end
function SetVehicleFixed(v) local _, alvo = veh(v) if alvo then return SixmRepairVehicle(alvo) end end
function SetVehicleDeformationFixed(v) end
function SetVehicleDoorOpen(v, door, loose, instant) local _, alvo = veh(v) if alvo then return SixmSetVehicleDoor(alvo, door, true) end end
function SetVehicleDoorShut(v, door, instant) local _, alvo = veh(v) if alvo then return SixmSetVehicleDoor(alvo, door, false) end end
-- o GTA VI da 0..1 (1.0 = carro novo, medido no jogo v170c); o FiveM usa 0..1000
function GetVehicleEngineHealth(v) local t = veh(v) return t and t.engineHealth and t.engineHealth * 1000.0 or 0.0 end
function GetVehicleBodyHealth(v) local t = veh(v) return t and t.bodyHealth and t.bodyHealth * 1000.0 or 0.0 end
function GetVehicleFuelLevel(v) if v ~= CUR then return 0.0 end local f = SixmGetVehicleFuel() return f and f * 100.0 or 0.0 end
function SetVehicleFuelLevel(v, l) if v == CUR then return SixmSetVehicleFuel((tonumber(l) or 0) / 100.0) end end
function NetworkGetEntityIsNetworked(e) return true end
function SetEntityAsMissionEntity() end
function SetVehicleHasBeenOwnedByPlayer() end
function SetVehicleNeedsToBeHotwired() end
function SetVehRadioStation() end

-- ---------------------------------------------------------------- v189: carros criados por script e carros do servidor
-- CreateVehicle no cliente pede o carro ao carro.rs (nome do GTA V/addon -> carro parecido do GTA VI, senão kamacho;
-- um carro de script por vez, como o `N carro`; precisa de carros = 1 no sixm.ini). O handle volta na hora; o carro
-- aparece alguns segundos depois. Carro do servidor: o handle é o id da entidade (>= 1024, igual no servidor).
local SCRIPT0, scriptCar, nScript = 0x7E100000, nil, 0
local function srvId(e) e = math.tointeger(e) if e and e >= 1024 and e <= 0xFFFF and e ~= CUR and e ~= NEAR then return e end end
local function srvVeh(e)
  local id = srvId(e)
  if not id then return nil end
  local x, y, z, h, m = __carro_servidor(id)
  if x then return { x = x, y = y, z = z, h = h, model = m } end
end
local function ehScript(e) return scriptCar ~= nil and e == scriptCar.h end
-- GetHashKey/joaat lembram o nome: o servidor do FiveM cria o carro com joaat(nome) e aqui chega só o número
do
  local vistos, n = {}, 0
  local function lembrar(s)
    if type(s) == 'string' and not vistos[s] and n < 4096 then vistos[s] = true n = n + 1 __carro_nome(s) end
  end
  local gh, jo = GetHashKey, joaat
  if gh then GetHashKey = function(s) lembrar(s) return gh(s) end end
  if jo then joaat = function(s) lembrar(s) return jo(s) end end
end
function CreateVehicle(model, x, y, z, h, isNetwork, ...)
  if type(x) == 'table' then x, y, z, h = x.x, x.y, x.z, x.w or y end
  local nome = type(model) == 'string' and model or tostring(math.tointeger(tonumber(model)) or model)
  local ok, msg = __carro_criar(nome, tonumber(x) or 0.0, tonumber(y) or 0.0, tonumber(z) or 0.0, tonumber(h) or 0.0)
  _log(('^3[multiSIX] CreateVehicle(%s): %s^0'):format(nome, tostring(msg)))
  if not ok then return 0 end
  nScript = nScript + 1
  scriptCar = { h = SCRIPT0 + nScript, model = type(model) == 'string' and GetHashKey(model) or model }
  return scriptCar.h
end
local function sentar(ped, v, seat, quem)
  if ped ~= me() then return warn(quem, 'só no seu personagem') end
  seat = math.tointeger(tonumber(seat) or -1) or -1
  if ehScript(v) then return __carro_sentar(nil, seat) end
  local id = srvId(v)
  if id then return __carro_sentar(id, seat) end
  warn(quem, 'só no carro criado por CreateVehicle ou num carro do servidor')
end
function TaskWarpPedIntoVehicle(ped, v, seat) return sentar(ped, v, seat, 'TaskWarpPedIntoVehicle') end
function SetPedIntoVehicle(ped, v, seat) return sentar(ped, v, seat, 'SetPedIntoVehicle') end
-- o servidor (TaskWarpPedIntoVehicle/SetPedIntoVehicle do lado do servidor) manda este evento ao jogador
RegisterNetEvent('__sixm:sentar', function(v, seat) sentar(me(), v, seat, 'TaskWarpPedIntoVehicle') end)
local function apagar(e, quem)
  if ehScript(e) then scriptCar = nil return __carro_apagar() end
  if srvVeh(e) then return warn(quem, 'carro do servidor: só o servidor apaga (DeleteEntity no servidor)') end
  warn(quem, 'só o carro criado por CreateVehicle neste cliente')
end
function DeleteVehicle(v) return apagar(v, 'DeleteVehicle') end
local oldDelete = rawget(_G, 'DeleteEntity')
function DeleteEntity(e)
  -- só carro do servidor que está no snapshot: props locais (ids 1024..65535) seguem para o DeleteEntity de antes
  if ehScript(e) or srvVeh(e) then return apagar(e, 'DeleteEntity') end
  if oldDelete then return oldDelete(e) end
  warn('DeleteEntity', 'só o carro criado por CreateVehicle neste cliente')
end
local oldExists2, oldCoords, oldHeading = DoesEntityExist, GetEntityCoords, GetEntityHeading
function DoesEntityExist(e) if ehScript(e) or srvVeh(e) then return true end return oldExists2(e) end
function GetEntityCoords(e, ...) local v = srvVeh(e) if v then return vector3(v.x, v.y, v.z) end return oldCoords(e, ...) end
function GetEntityHeading(e) local v = srvVeh(e) if v then return v.h end return oldHeading(e) end
local oldIsVeh, oldIsPed, oldModel2 = IsEntityAVehicle, IsEntityAPed, GetEntityModel
function IsEntityAVehicle(e) return ehScript(e) or srvVeh(e) ~= nil or oldIsVeh(e) end
function IsEntityAPed(e) if ehScript(e) or srvVeh(e) then return false end return oldIsPed(e) end
function GetEntityModel(e)
  if ehScript(e) then return scriptCar.model end
  local v = srvVeh(e)
  if v then return math.tointeger(tonumber(v.model)) or GetHashKey(v.model) end
  return oldModel2(e)
end

-- ---------------------------------------------------------------- teclas (teclado padrão do FiveM no PC)
local VK = {
  [0] = 0x56, [18] = 0x0D, [19] = 0x12, [20] = 0x5A, [21] = 0x10, [22] = 0x20, [23] = 0x46, [24] = 0x01, [25] = 0x02,
  [26] = 0x43, [29] = 0x42, [32] = 0x57, [33] = 0x53, [34] = 0x41, [35] = 0x44, [36] = 0x11, [37] = 0x09, [38] = 0x45,
  [44] = 0x51, [45] = 0x52, [46] = 0x45, [47] = 0x47, [48] = 0x5A, [51] = 0x45, [52] = 0x51, [56] = 0x78, [57] = 0x79,
  [73] = 0x58, [74] = 0x48, [101] = 0x48, [104] = 0x48, [140] = 0x52, [157] = 0x31, [158] = 0x32, [159] = 0x36,
  [160] = 0x33, [161] = 0x37, [162] = 0x38, [163] = 0x39, [164] = 0x34, [165] = 0x35, [166] = 0x74, [167] = 0x75,
  [168] = 0x76, [169] = 0x77, [170] = 0x72, [172] = 0x26, [173] = 0x28, [174] = 0x25, [175] = 0x27, [176] = 0x0D,
  [177] = 0x08, [178] = 0x2E, [182] = 0x4C, [191] = 0x0D, [194] = 0x08, [199] = 0x50, [200] = 0x1B, [201] = 0x0D,
  [202] = 0x08, [213] = 0x24, [214] = 0x2E, [243] = 0xC0, [244] = 0x4D, [245] = 0x54, [246] = 0x59, [249] = 0x4E,
  [288] = 0x70, [289] = 0x71, [303] = 0x55, [305] = 0x42, [306] = 0x4E, [311] = 0x4B, [318] = 0x74, [322] = 0x1B,
  [323] = 0x58, [344] = 0x7A,
}
local cur, prev, disabled = {}, {}, {}
local function down(c) local vk = VK[c] if not vk then return false end if cur[vk] == nil then cur[vk] = __key(vk) end return cur[vk] end
local function was(c) local vk = VK[c] return vk and prev[vk] or false end
local function usable() return not IsNuiFocused() end
function IsControlPressed(g, c) return usable() and not disabled[c] and down(c) end
function IsControlJustPressed(g, c) return usable() and not disabled[c] and down(c) and not was(c) end
function IsControlJustReleased(g, c) return usable() and not disabled[c] and not down(c) and was(c) end
function IsControlReleased(g, c) return not IsControlPressed(g, c) end
function IsDisabledControlPressed(g, c) return usable() and down(c) end
function IsDisabledControlJustPressed(g, c) return usable() and down(c) and not was(c) end
function IsDisabledControlJustReleased(g, c) return usable() and not down(c) and was(c) end
function DisableControlAction(g, c) disabled[c] = true end
function EnableControlAction(g, c) disabled[c] = nil end
function DisableAllControlActions(g) for c in pairs(VK) do disabled[c] = true end end
function EnableAllControlActions(g) disabled = {} end
function IsControlEnabled(g, c) return not disabled[c] end
function IsInputDisabled(i) return i ~= 2 end -- teclado e mouse

-- ---------------------------------------------------------------- textos e avisos (desenhados pelas telas do multiSIX)
local labels, buf, mode, frame = {}, {}, nil, {}
local prevKeys
function AddTextEntry(k, v) labels[k] = v end
function GetLabelText(k) return labels[k] or k end
local function start(m, entry) mode = m buf = {} if entry and entry ~= 'STRING' and entry ~= 'CELL_EMAIL_BCON' then buf[1] = labels[entry] or entry end end
local function add(s) buf[#buf + 1] = tostring(s) end
local function text() local t = table.concat(buf) mode = nil buf = {} return (t:gsub('~[%a]~', ''):gsub('~n~', '\n')) end
BeginTextCommandThefeedPost = function(e) start('feed', e) end
SetNotificationTextEntry = BeginTextCommandThefeedPost
AddTextComponentSubstringPlayerName = add
AddTextComponentString = add
AddTextComponentSubstringKeyboardDisplay = add
AddTextComponentSubstringTextLabel = function(k) add(labels[k] or k) end
AddTextComponentInteger = function(n) add(math.tointeger(n) or n) end
AddTextComponentFloat = function(n, d) add(string.format('%.' .. (tonumber(d) or 2) .. 'f', tonumber(n) or 0)) end
AddTextComponentFormattedInteger = AddTextComponentInteger
EndTextCommandThefeedPostTicker = function() local t = text() if t ~= '' then ShowNotification(t) end return 0 end
DrawNotification = EndTextCommandThefeedPostTicker
EndTextCommandThefeedPostTickerWithTokens = EndTextCommandThefeedPostTicker
ThefeedSetNextPostBackgroundColor = function() end
BeginTextCommandDisplayHelp = function(e) start('help', e) end
EndTextCommandDisplayHelp = function() frame.help = text() end
DisplayHelpTextThisFrame = function(k) frame.help = labels[k] or k end
BeginTextCommandPrint = function(e) start('sub', e) end
EndTextCommandPrint = function(ms) local t = text() if t ~= '' then ShowNotification(t) end end
local style = {}
SetTextFont = function(f) style.font = f end
SetTextScale = function(a, b) style.scale = tonumber(b) or tonumber(a) end
SetTextColour = function(r, g, b, a) style.color = string.format('#%02x%02x%02x%02x', r or 255, g or 255, b or 255, a or 255) end
SetTextCentre = function(on) style.centre = on end
SetTextOutline = function() end
SetTextDropShadow = function() end
SetTextDropshadow = function() end
SetTextEdge = function() end
SetTextProportional = function() end
SetTextWrap = function() end
SetTextJustification = function() end
SetTextRightJustify = function() end
BeginTextCommandDisplayText = function(e) start('draw', e) end
SetTextEntry = BeginTextCommandDisplayText
-- posição na tela de pontos do mundo: pedidos do quadro vão ao jogo, a resposta chega no quadro seguinte
local projWant, projKeys, projLast = {}, {}, {}
local function pkey(x, y, z) return string.format('%.1f|%.1f|%.1f', x, y, z) end
local function project(x, y, z)
  if type(x) == 'table' then x, y, z = x.x, x.y, x.z end
  x, y, z = tonumber(x), tonumber(y), tonumber(z)
  if not (x and y and z) then return nil end
  local k = pkey(x, y, z)
  if not projKeys[k] and #projWant < 64 then projWant[#projWant + 1] = { x, y, z } projKeys[k] = #projWant end
  return projLast[k]
end
function GetScreenCoordFromWorldCoord(x, y, z) local r = project(x, y, z) if r then return true, r[1], r[2] end return false, -1.0, -1.0 end
function World3dToScreen2d(x, y, z) return GetScreenCoordFromWorldCoord(x, y, z) end
local origin
SetDrawOrigin = function(x, y, z) if type(x) == 'table' then x, y, z = x.x, x.y, x.z end origin = { x, y, z } end
ClearDrawOrigin = function() origin = nil end
EndTextCommandDisplayText = function(x, y)
  local t = text()
  local px, py = tonumber(x) or 0, tonumber(y) or 0
  if origin then
    local r = project(origin[1], origin[2], origin[3])
    if not r then style = {} return end
    px, py = r[1] + px, r[2] + py
    style.centre = true
  end
  frame.draw = frame.draw or {}
  frame.draw[#frame.draw + 1] = { t = t, x = px, y = py, s = style }
  style = {}
end
DrawText = EndTextCommandDisplayText
local shown = {}
local function flush()
  if frame.help and frame.help ~= '' then
    if shown.help ~= frame.help then
      SetUi('__fivem_help', { tipo = 'coluna', posicao = 'topo-esquerda', x = 28, y = 28, padding = 14, fundo = '#0c0a08d9', raio = 8,
        { tipo = 'texto', texto = frame.help, tamanho = 18 } })
      shown.help = frame.help
    end
  elseif shown.help then RemoveUi('__fivem_help') shown.help = nil end
  if frame.draw then
    local kids = { tipo = 'camada', posicao = 'topo-esquerda', largura = 1920, altura = 1080 }
    for i, d in ipairs(frame.draw) do
      local size = math.floor(((d.s.scale or 0.35) * 48) + 0.5)
      local px = math.floor(d.x * 1920)
      if d.s.centre then px = px - math.floor(#d.t * size * 0.26) end -- centro aproximado (largura média da letra)
      kids[i] = { tipo = 'texto', texto = d.t, posicao = 'topo-esquerda', x = px, y = math.floor(d.y * 1080), tamanho = size, cor = d.s.color }
    end
    local key = json.encode(kids)
    if shown.draw ~= key then SetUi('__fivem_text', kids) shown.draw = key end
  elseif shown.draw then RemoveUi('__fivem_text') shown.draw = nil end
  frame = {}
  -- pontos pedidos neste quadro -> jogo; respostas do pedido anterior -> cache por posição
  local res, last = __proj_get(), projLast
  projLast = {}
  for k, i in pairs(prevKeys or {}) do local r = res[i] if r then projLast[k] = r end end
  if #projWant > 0 or next(prevKeys or {}) then __proj_set(projWant) end
  prevKeys = projKeys
  projWant, projKeys = {}, {}
end

-- ---------------------------------------------------------------- blips e GPS
local blips, nextBlip = {}, 0x40000000
local function push(id)
  local b = blips[id]
  if b then __blip_set(id, b.x, b.y, b.z, b.sprite, b.colour, b.scale) end
end
function AddBlipForCoord(x, y, z)
  if type(x) == 'table' then x, y, z = x.x, x.y, x.z end
  nextBlip = nextBlip + 1
  blips[nextBlip] = { x = tonumber(x) or 0, y = tonumber(y) or 0, z = tonumber(z) or 0 }
  push(nextBlip)
  return nextBlip
end
function AddBlipForEntity(e) local p = GetEntityCoords(e) return AddBlipForCoord(p.x, p.y, p.z) end
function AddBlipForRadius(x, y, z, r) warn('AddBlipForRadius', 'área no mapa: virou um ponto') return AddBlipForCoord(x, y, z) end
function DoesBlipExist(b) return blips[b] ~= nil end
function RemoveBlip(b) if blips[b] then blips[b] = nil __blip_del(b) end end
function SetBlipCoords(b, x, y, z) local t = blips[b] if t then if type(x) == 'table' then x, y, z = x.x, x.y, x.z end t.x, t.y, t.z = x, y, z push(b) end end
function GetBlipCoords(b) local t = blips[b] return t and vector3(t.x, t.y, t.z) or vector3() end
-- ícones do GTA V (números) não existem no GTA VI: só hash de ícone do GTA VI é usado
function SetBlipSprite(b, s) local t = blips[b] if t then s = tonumber(s) or 0 if s > 0xFFFF then t.sprite = s push(b) else warn('SetBlipSprite', 'ícone do GTA V (número) não existe no GTA VI; fica o ícone padrão') end end end
function SetBlipColour(b, c) local t = blips[b] if t then t.colour = tonumber(c) push(b) end end
function SetBlipScale(b, s) local t = blips[b] if t then t.scale = tonumber(s) push(b) end end
function SetBlipDisplay() end
function SetBlipAsShortRange() end
function SetBlipHighDetail() end
function SetBlipCategory() end
function SetBlipAlpha() end
function SetBlipRoute(b, on) local t = blips[b] if t and on then __waypoint(t.x, t.y, t.z) elseif not on then __waypoint(nil) end end
function SetBlipRouteColour() end
function BeginTextCommandSetBlipName(e) start('blip', e) end
function EndTextCommandSetBlipName(b) text() end
function SetNewWaypoint(x, y) __waypoint(tonumber(x) or 0, tonumber(y) or 0, 0.0) end
function ClearGpsPlayerWaypoint() __waypoint(nil) end

-- ---------------------------------------------------------------- tela, câmera, rede, diversos sem efeito no multiSIX
function IsScreenFadedOut() return false end
function IsScreenFadedIn() return true end
function IsScreenFadingOut() return false end
function IsScreenFadingIn() return false end
function DoScreenFadeOut() warn('DoScreenFadeOut', 'escurecer a tela ainda não existe no multiSIX') end
function DoScreenFadeIn() end
function IsPauseMenuActive() return false end
function GetActiveScreenResolution() return 1920, 1080 end
function GetScreenResolution() return 1920, 1080 end
function GetAspectRatio() return 16 / 9 end
function HideHudComponentThisFrame() end
function HideHudAndRadarThisFrame() end
function DisplayRadar() end
function DisplayHud() end
function SetPlayerWantedLevel() end
function SetPlayerWantedLevelNow() end
function ClearPlayerWantedLevel() end
function GetPlayerWantedLevel() return 0 end
function SetMaxWantedLevel() end
function SetPoliceIgnorePlayer() end
function SetDispatchCopsForPlayer() end
function SetEveryoneIgnorePlayer() end
function SetCanAttackFriendly() end
function NetworkSetFriendlyFireOption() end
function SetPlayerHealthRechargeMultiplier() end
function SetPlayerTargetingMode() end
function SetPedConfigFlag() end
function GetPedConfigFlag() return false end
function SetEntityProofs() end
function SetPlayerCanDoDriveBy() end
function SetRelationshipBetweenGroups() end
function NetworkIsPlayerActive(p) return DoesEntityExist(p) end
function NetworkIsSessionStarted() return true end
function NetworkIsPlayerTalking(p) return false end
function NetworkGetNetworkIdFromEntity(e) return e end
function NetworkGetEntityFromNetworkId(n) return n end
function NetworkDoesNetworkIdExist(n) return DoesEntityExist(n) end
function NetworkDoesEntityExistWithNetworkId(n) return DoesEntityExist(n) end
function NetToVeh(n) return n end
function NetToPed(n) return n end
function NetToObj(n) return n end
function VehToNet(v) return v end
function PedToNet(p) return p end
function ObjToNet(o) return o end
function GetGameTimer() return __now() end
function GetFrameTime() return 1 / 30 end
function GetFrameCount() return math.floor(__now() / 33) end
function RequestModel() end
function HasModelLoaded() return true end
function SetModelAsNoLongerNeeded() end
function IsModelInCdimage() return true end
function IsModelValid() return true end
function RequestAnimDict() end
function HasAnimDictLoaded() return true end
function RemoveAnimDict() end
function RequestStreamedTextureDict() end
function HasStreamedTextureDictLoaded() return true end
function RemoveNamedPtfxAsset() end
function GetDistanceBetweenCoords(x1, y1, z1, x2, y2, z2, use3d)
  local dx, dy, dz = x1 - x2, y1 - y2, (use3d == false) and 0 or (z1 - z2)
  return math.sqrt(dx * dx + dy * dy + dz * dz)
end
function Vdist(x1, y1, z1, x2, y2, z2) return GetDistanceBetweenCoords(x1, y1, z1, x2, y2, z2, true) end
function Vdist2(x1, y1, z1, x2, y2, z2) local d = Vdist(x1, y1, z1, x2, y2, z2) return d * d end
function Vmag(x, y, z) return math.sqrt(x * x + y * y + z * z) end
function GetPlayerIndex() return PlayerId() end
function GetPlayerPedScriptIndex(p) return GetPlayerPed(p) end
-- v192: o colete é do servidor (Vitals), o mesmo para mim e para os outros
function GetPedArmour(p) local _, a = __vitais(tonumber(p) or -1) return a or 0 end
function IsPlayerPlaying(p) return true end
function IsPlayerDead(p) return IsEntityDead(GetPlayerPed(p)) end

-- ---------------------------------------------------------------- por frame
local oldTick = __tick
function __tick(now)
  for vk, v in pairs(cur) do prev[vk] = v end
  for vk in pairs(prev) do cur[vk] = nil end
  for c, vk in pairs(VK) do if prev[vk] ~= nil then cur[vk] = __key(vk) end end
  local r = oldTick(now)
  flush()
  return r
end

-- ---------------------------------------------------------------- o resto: aviso em vez de "attempt to call a nil value"
do
  local names = {}
  for n in __fivem_nomes:gmatch('%S+') do names[n] = true end
  for _, n in ipairs({ 'DrawMarker', 'DrawLine', 'DrawBox', 'DrawRect', 'DrawSprite', 'SetPedComponentVariation', 'GetPedDrawableVariation',
    'SetPedPropIndex', 'SetVehicleMod', 'GetVehicleMod', 'ToggleVehicleMod', 'SetVehicleColours', 'GetVehicleColours',
    'SetVehicleNumberPlateText', 'GetVehicleNumberPlateText', 'TaskPlayAnim', 'StopAnimTask', 'IsEntityPlayingAnim',
    'RequestIpl', 'RemoveIpl', 'StartParticleFxLoopedAtCoord', 'UseParticleFxAssetNextCall', 'CreateCam', 'SetCamActive',
    'RenderScriptCams', 'DestroyCam', 'SetEntityCoords', 'SetEntityHeading', 'FreezeEntityPosition', 'SetEntityVisible',
    'SetEntityCollision', 'SetEntityInvincible', 'SetPlayerInvincible', 'CreateVehicle', 'CreatePed', 'CreateObject',
    'DeleteEntity', 'DeleteVehicle', 'SetPedIntoVehicle', 'TaskWarpPedIntoVehicle', 'GetOffsetFromEntityInWorldCoords',
    'GetGroundZFor_3dCoord', 'GetStreetNameAtCoord', 'GetStreetNameFromHashKey', 'GetGamePool', 'SetPedArmour',
    'GetGameplayCamRot', 'GetGameplayCamCoord', 'GetFinalRenderedCamCoord', 'SetCurrentPedWeapon', 'GetSelectedPedWeapon',
    'NetworkResurrectLocalPlayer', 'ClearPedTasks', 'ClearPedTasksImmediately', 'SetEntityVelocity', 'GetEntityVelocity',
    'SetPedCoordsKeepVehicle', 'RequestCollisionAtCoord', 'NewLoadSceneStart', 'SetFollowPedCamViewMode' }) do names[n] = true end
  -- v176: funcoes do FiveM que as bases (qb-core, qbx, ESX, ox_lib, vRP) chamam no cliente e que ainda nao existem
  -- no GTA VI. Lista medida por varredura dos clientes das bases. Cada uma avisa uma vez e devolve um valor neutro,
  -- para o script seguir em vez de morrer com 'attempt to call a nil value'.
  local extra = {}
  for n in ([[GetVehicleLivery IsVehicleTyreBurst IsVehicleNeonLightEnabled IsToggleModOn GetVehicleExtraColours SetVehicleExtraColours SetVehicleDirtLevel GetVehicleModVariation GetPedBoneIndex DoesExtraExist StopParticleFxLooped SetVehicleNeonLightEnabled SetVehicleLivery SetVehicleExtra SetPlayerModel SetParticleFxNonLoopedColour SetParticleFxNonLoopedAlpha SetParticleFxLoopedColour SetParticleFxLoopedAlpha SetEntityCoordsNoOffset SetDuiUrl ReleaseSoundId NetworkIsInTutorialSession NetworkGetEntityOwner IsVehicleExtraTurnedOn IsVehicleDoorDamaged GetWorldPositionOfEntityBone GetVehicleWindowTint GetVehicleWheelType GetVehicleTyreSmokeColor GetVehicleNumberPlateTextIndex GetVehicleNeonLightsColour GetGameBuildNumber GetEntityType GetEntityBoneIndexByName AttachEntityToEntity TaskStartScenarioInPlace TaskLeaveVehicle StopScreenEffect StartScreenEffect StartParticleFxNonLoopedOnPedBone StartParticleFxNonLoopedOnEntity StartParticleFxNonLoopedAtCoord StartParticleFxLoopedOnEntityBone StartParticleFxLoopedOnEntity SetVehicleWindowTint SetVehicleWheelType SetVehicleTyreFixed SetVehicleTyreBurst SetVehicleOnGroundProperly SetVehicleNumberPlateTextIndex SetVehicleModKit SetVehicleEngineHealth SetVehicleDoorsLockedForPlayer SetVehicleAsNoLongerNeeded SetTimecycleModifier SetTextRenderId SetScaleformMovieAsNoLongerNeeded SetRichPresence SetPtfxAssetNextCall SetPlayerTalkingOverride SetPlayerControl SetPedWeaponTintIndex SetPedStealthMovement SetPedHeadOverlay SetPedAoBlobRendering SetPauseMenuActive SetParticleFxLoopedEvolution SetNuiFocusKeepInput SetHudComponentSize SetFloatingHelpTextWorldPosition SetFloatingHelpTextStyle SetEntityQuaternion SetEntityOrphanMode SetEntityAlpha SetDiscordRichPresenceAction SetCursorLocation SetCamCoord SetBlipFlashesAlternate SetBlipFlashes ResetEntityAlpha ReleaseScriptAudioBank ReleaseNamedScriptAudioBank ReleaseNamedRendertarget PlaySoundFrontend NetworkStartSoloTutorialSession NetworkSetTalkerProximity NetworkIsPlayerConnected NetworkGetPlayerIndexFromPed IsVehicleWindowIntact IsVehicleWheelBrokenOff IsVehicleBumperBrokenOff IsVehicleAConvertible IsPedRagdoll IsPedFalling IsPedCuffed IsPedAPlayer IsNuiFocusKeepingInput IsNetworkLoadingScene HasNamedPtfxAssetLoaded HasCollisionLoadedAroundEntity HasAnimSetLoaded GetVehicleXenonLightsColor GetVehicleWheelWidth GetVehicleWheelSize GetVehicleTyresCanBurst GetVehicleType GetVehicleRoofLivery GetVehiclePetrolTankHealth GetVehiclePedIsTryingToEnter GetVehicleOilLevel GetVehicleNumberOfWheels GetVehicleInteriorColor GetVehicleDirtLevel GetVehicleDashboardColour GetVehicleCustomSecondaryColour GetVehicleCustomPrimaryColour GetVehicleClass GetSoundId GetSeatPedIsTryingToEnter GetResourceMetadata GetPlayerPing GetPlayerIdentifiers GetPlayerIdentifierByType GetPlayerFromIndex GetPlayerEP GetPedSourceOfDeath GetPedParachuteState GetPedHeadOverlayNum GetPedCauseOfDeath GetPedBoneCoords GetNumberOfPedTextureVariations GetNumberOfPedPropTextureVariations GetNumberOfPedPropDrawableVariations GetNumberOfPedDrawableVariations GetNumResourceMetadata GetNumPlayerIndices GetNumHairColors GetNameOfZone GetModTextLabel GetMakeNameFromVehicleModel GetLiveryName GetIsVehicleSecondaryColourCustom GetIsVehiclePrimaryColourCustom GetIsRightVehicleHeadlightDamaged GetIsLeftVehicleHeadlightDamaged GetIsDoorValid GetEntityRoutingBucket GetEntityQuaternion GetDriftTyresEnabled GetClockMinutes GetClockHours GetAmmoInPedWeapon FindNextVehicle FindFirstVehicle EndTextCommandThefeedPostMessagetext EndFindVehicle DrawScaleformMovieFullscreen DoesAnimDictExist CreateVehicleServerSetter ClearPedProp CancelEvent]]):gmatch('%S+') do extra[n] = true end
  -- 'carregado?': sim, senao o script fica preso num laco esperando
  local sim = { HasAnimSetLoaded = true, HasNamedPtfxAssetLoaded = true, HasCollisionLoadedAroundEntity = true,
    DoesAnimDictExist = true, NetworkIsPlayerConnected = true, IsPedAPlayer = true }
  local tres = { GetVehicleCustomPrimaryColour = true, GetVehicleCustomSecondaryColour = true, GetVehicleTyreSmokeColor = true,
    GetVehicleNeonLightsColour = true, GetPedBoneCoords = true, GetWorldPositionOfEntityBone = true }
  local dois = { GetVehicleExtraColours = true }
  -- devolvem (achou?, valor) no FiveM
  local par = { GetGroundZFor_3dCoord = true, GetGroundZExcludingObjectsFor_3dCoord = true, GetHudScreenPositionFromWorldPosition = true,
    GetAmmoInClip = true, GetMaxAmmo = true, GetPedLastWeaponImpactCoord = true, GetCurrentPedWeapon = true,
    GetCurrentPedVehicleWeapon = true, GetPedLastDamageBone = true, GetGroundZAndNormalFor_3dCoord = true, GetClosestVehicleNode = true,
    GetNthClosestVehicleNode = true, GetSafeCoordForPed = true, GetClosestVehicleNodeWithHeading = true }
  -- v181: qualquer outro nome com cara de nativa do GTA V (Verbo + Palavra: SetPedX, GetAmmoInClip, NetworkOverride...)
  -- que o GTA VI nao tem: avisa uma vez e devolve um valor neutro. Nomes que os scripts usam como tabela/flag
  -- (Config, Utils, vRP...) nao tem esses verbos, entao continuam nil.
  local verbos = { 'Get', 'Set', 'Is', 'Has', 'Does', 'Can', 'Was', 'Network', 'Request', 'Remove', 'Add', 'Create', 'Delete',
    'Clear', 'Draw', 'Start', 'Stop', 'Begin', 'End', 'Task', 'Play', 'Enable', 'Disable', 'Display', 'Hide', 'Show', 'Invalidate',
    'Override', 'Release', 'Reset', 'Apply', 'Attach', 'Detach', 'Freeze', 'Load', 'Restore', 'Force', 'Activate', 'Cancel',
    'Destroy', 'Render', 'Shake', 'Stat', 'Prepare', 'Trigger', 'Modify', 'Distant', 'Suppress', 'Block', 'Allow', 'Toggle',
    'Register', 'Unregister', 'Animpostfx', 'Pin', 'Unpin', 'Ped', 'Hud', 'On', 'Thefeed', 'Explode', 'Shoot', 'Give', 'Make',
    'Set', 'Simulate', 'Refill', 'Replace', 'Spawn', 'Unlock', 'Lock', 'Switch', 'Use', 'Update', 'Open', 'Close', 'Instantly',
    'Place', 'Pause', 'Unpause', 'Fade', 'Do', 'Find', 'Advance', 'Cap', 'Bypass', 'Change', 'Request', 'Send', 'Point', 'Stop',
    'Scaleform', 'Push', 'Pop', 'Call', 'Network', 'Task', 'Stat', 'Leaderboards', 'Ui', 'Cam', 'Interior', 'Water', 'Weapon' }
  local function nativa(k)
    if #k < 8 or not k:match('^%u%l+%u%w*$') then return false end
    for _, v in ipairs(verbos) do
      if k:sub(1, #v) == v and k:sub(#v + 1, #v + 1):match('%u') then return true end
    end
    return false
  end
  local function padrao(k)
    if sim[k] then return function() warn(k) return true end end
    if tres[k] then
      if k:find('Coords') or k:find('Position') then return function() warn(k) return vector3(0.0, 0.0, 0.0) end end
      return function() warn(k) return 0, 0, 0 end
    end
    if dois[k] then return function() warn(k) return 0, 0 end end
    if par[k] then return function() warn(k) return false, 0 end end
    -- 'carregou?/pronto?': sim (senao o script fica preso num laco esperando o GTA V)
    if (k:match('^Has') and k:match('Loaded$')) or (k:match('^Is') and (k:match('Ready$') or k:match('Loaded$'))) then
      return function() warn(k) return true end
    end
    if k:match('^Is') or k:match('^Has') or k:match('^Does') or k:match('^Was') or k:match('^Can') or k:match('^GetIs') or k:match('^GetHas') then
      return function() warn(k) return false end
    end
    if k:match('^Get') then
      if k:find('Identifiers') or k:find('Pool') then return function() warn(k) return {} end end
      if (k:find('Coord') or k:find('Velocity') or k:find('Rot') or k:find('Vector') or k:find('Position') or k:find('Offset'))
          and not k:find('Ratio') then
        return function() warn(k) return vector3(0.0, 0.0, 0.0) end
      end
      if k:find('Health') then return function() warn(k) return 1000.0 end end
      return function() warn(k) return 0 end
    end
    return function() warn(k) return nil end
  end
  local mt = getmetatable(_G) or {}
  local oldIndex = mt.__index
  mt.__index = function(t, k)
    if oldIndex then
      local v
      if type(oldIndex) == 'function' then v = oldIndex(t, k) else v = oldIndex[k] end
      if v ~= nil then return v end
    end
    if type(k) == 'string' and (names[k] or extra[k] or nativa(k)) then
      local f = padrao(k)
      rawset(t, k, f)
      return f
    end
    return nil
  end
  setmetatable(_G, mt)
end
