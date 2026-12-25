-- name: Мой модуль
-- author: имя
-- version: 1.0
-- description: Что делает модуль (строк description может быть несколько).
-- api: 1
-- needs: ffmpeg

local m = {}

-- свои кнопки; files: photo, video, audio, pdf, other
m.buttons = {
  { id = "quiet", title = "Тише", icon = "audio", files = { "audio" },
    window = { { id = "db", type = "slider", title = "На сколько дБ", min = 1, max = 30, default = 6 } } },
}

-- встроенные кнопки: спрятать, переименовать, поставить первыми
-- m.hide = { "Фильтр", "gif" }
-- m.rename = { ["Сжать"] = "Ужать" }
-- m.first = { "Кадр" }
-- свой цвет выделения
-- m.accent = { 255, 90, 160 }

function m.quiet(files, values)
  for _, file in ipairs(files) do
    ffmpeg { "-i", file, "-af", "volume=-" .. values.db .. "dB", output(file, "_quiet") }
  end
  notify("Готово")
end

return m
