-- name: Эквалайзер
-- author: BigFloppa9
-- version: 1.1
-- description: Десять полос с графиком и прослушиванием. Точки на кривой тянутся мышью,
-- description: звук меняется на ходу. «Применить» сохраняет копию файла с _eq.
-- api: 1
-- needs: ffmpeg
-- Пример модуля: своя кнопка для аудио и видео, окно с ползунками и обработка через ffmpeg.

local bands = { 60, 170, 310, 600, 1000, 3000, 6000, 12000, 14000, 16000 }
local m = {}

local window = {}
for _, hz in ipairs(bands) do
  window[#window + 1] = { id = "f" .. hz, type = "band", hz = hz, title = hz >= 1000 and (hz // 1000 .. "к") or tostring(hz), min = -12, max = 12, default = 0 }
end
window[#window + 1] = { id = "limit", type = "toggle", title = "Защита от перегруза", default = true }

m.buttons = {
  { id = "eq", title = "Эквалайзер", icon = "audio", files = { "audio", "video" }, window = window, preview = "chain" },
}

-- фильтр ffmpeg по значениям окна: его же слушают в окне (preview)
function m.chain(values)
  local chain = {}
  for _, hz in ipairs(bands) do
    local gain = values["f" .. hz]
    if gain ~= 0 then
      chain[#chain + 1] = string.format("equalizer=f=%d:t=o:w=1:g=%.1f", hz, gain)
    end
  end
  if values.limit and #chain > 0 then chain[#chain + 1] = "alimiter=limit=0.95" end
  return table.concat(chain, ",")
end

-- values - то, что выставлено в окне (по id)
function m.eq(files, values)
  local chain = m.chain(values)
  if chain == "" then return notify("Все полосы на нуле, менять нечего") end

  for _, file in ipairs(files) do
    ffmpeg { "-i", file, "-af", chain, "-c:v", "copy", output(file, "_eq") }
  end
  notify("Эквалайзер применён")
end

return m
