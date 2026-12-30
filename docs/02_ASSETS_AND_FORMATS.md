# 02. Ассеты и форматы файлов

## 1. Структура каталога `assets/`

```text
assets/
├── Music/                       # 6 потоковых OGG-треков
│   ├── mainmenu.ogg             # Трек 1: главное меню, карта, магазин, трофеи
│   ├── storyline.ogg            # Трек 2: сюжетные вставки, газеты, победа
│   ├── bonuslevel.ogg           # Трек 3: 4 бонусные мини-игры
│   ├── gameplay1.ogg            # Трек 0 (цикл 1/3)
│   ├── gameplay2.ogg            # Трек 0 (цикл 2/3)
│   └── gameplay3.ogg            # Трек 0 (цикл 3/3)
└── Data/
    ├── CapsAnimation.dat        # Раскладки кадров фишек и плиток Memory
    ├── Config/                  # Options.ini, Gems.cfg, Score.cfg, Bonus.cfg, Skin.cfg, Totems.cfg, Background.cfg, SyncFlag.ini
    ├── Fonts/                   # 4 бинарных шрифта .vfd + 4 текстуры .tga + AdditionalFonts.lst
    ├── Forms/                   # 25 UI-форм .vsf + Textures.lst (49 записей)
    ├── Gfx/                     # 166 изображений: 56 PNG, 38 TGA, 64 JPG (вкл. 16 пар _alpha.jpg), 8 BMP
    ├── Lvl/                     # 9 файлов переопределения уровней .lvl
    ├── Players/                 # Пустой каталог для сохранений профилей игроков
    ├── Sfx/                     # 70 OGG-звуков + Ogg.lst + Vol.cfg
    └── Txt/                     # Strings.txt, Shop.txt, Trophies.txt, Story.txt
```

> **Кодировка всех текстовых файлов** (`.cfg`, `.ini`, `.vsf`, `.txt`, `.lst`, `.dat`, `.lvl`): **Windows-1251 (CP1251)**. В Rust декодировать через `encoding_rs::WINDOWS_1251.decode(&bytes)`.

## 2. Загрузка текстур и парные альфа-маски (`_alpha.jpg`)

### Формат `assets/Data/Forms/Textures.lst`
Каждая непустая строка имеет вид:
```text
"<filename>" "<alias>" <color_flag> <alpha_flag>
```
Примеры:
```text
"PanelQuest.jpg" "PanelQuest" n 1
"ShopFrame.jpg" "ShopFrame" n p
"ShopBW.png" "ShopBW" a 1
```
- `<filename>` — имя файла внутри `assets/Data/Gfx/`.
- `<alias>` — строковый ключ, на который ссылаются `.vsf`-формы в директиве `Texture "<alias>"`.
- `<color_flag>`: `n` = обычное RGBA-изображение; `a` = используется с альфа-прозрачностью (обычно `ShopBW.png`, `Daw.tga`).
- `<alpha_flag>`: `1` = альфа-канал берётся из самого файла (или 255 для RGB JPG/BMP); **`p`** = **парный альфа-файл**! Загрузить `<base>_alpha.jpg` из той же папки и подставить его канал `R` (яркость) как альфа-канал основного изображения.

### Полный список всех 16 пар `JPG + _alpha.jpg`
Некоторые пары загружаются не через `Textures.lst`, а напрямую по имени из `.cfg` или кода сцен — загрузчик обязан автоматически проверять наличие `<stem>_alpha.jpg` (или учитывать флаг `p`):

1. `AllGemLights.jpg` + `AllGemLights_alpha.jpg` — ореолы и блики кристаллов на поле.
2. `Cloud.jpg` + `Cloud_alpha.jpg` — облака на фоновых сценах.
3. `DoorFoliage.jpg` + `DoorFoliage_alpha.jpg` — колышущаяся листва (Эпизод 4).
4. `FireCloud.jpg` + `FireCloud_alpha.jpg` — облако пламени/дыма взрывов.
5. `Flare.jpg` + `Flare_alpha.jpg` — световые вспышки и блики камней.
6. `Intro.jpg` + `Intro_alpha.jpg` — элементы интро-заставки.
7. `JungleFlareRays.jpg` + `JungleFlareRays_alpha.jpg` — вращающиеся лучи света (Эпизоды 1 и 2).
8. `MainElements.jpg` + `MainElements_alpha.jpg` — детали портрета, карты и волос (Главное меню).
9. `MainFoliage.jpg` + `MainFoliage_alpha.jpg` — листва переднего/заднего плана (Главное меню).
10. `MuseumDust.jpg` + `MuseumDust_alpha.jpg` — слои пыли в лучах (Эпизоды 1 и 5).
11. `Sand.jpg` + `Sand_alpha.jpg` — частицы/текстура песка.
12. `ShopFrame.jpg` + `ShopFrame_alpha.jpg` — рамка магазина.
13. `TotemShadows.jpg` + `TotemShadows_alpha.jpg` — тени тотемов на постаменте.
14. `TreasuryElements.jpg` + `TreasuryElements_alpha.jpg` — крышка и элементы сундука (Эпизод 5).
15. `Trophies.jpg` + `Trophies_alpha.jpg` — атлас 24 медалей трофеев.
16. `ValleyFlareRays.jpg` + `ValleyFlareRays_alpha.jpg` — вращающиеся лучи света (Эпизод 3).

### Алгоритм склейки в Rust
```rust
pub fn load_rgba_pair(rgb_path: &Path, alpha_path: Option<&Path>) -> image::RgbaImage {
    let mut rgb = image::open(rgb_path).expect("load rgb").to_rgba8();
    if let Some(ap) = alpha_path.filter(|p| p.exists()) {
        let alpha = image::open(ap).expect("load alpha").to_luma8();
        let (w, h) = rgb.dimensions();
        for y in 0..h {
            for x in 0..w {
                let a = if x < alpha.width() && y < alpha.height() {
                    alpha.get_pixel(x, y)[0]
                } else {
                    255
                };
                rgb.get_pixel_mut(x, y)[3] = a;
            }
        }
    }
    rgb
}
```

### Особые файлы изображений
- **`.tga` (38 файлов)**: большинство сжаты **RLE 32bpp** (type 10), встречаются несжатые 32bpp (type 2). Крейт `image` с фичей `tga` поддерживает оба варианта.
- **`.bmp` (8 файлов, 24bpp RGB)**:
  - `White.bmp` — белая заливка для прямоугольников и оверлеев.
  - `BarGems.bmp` — маска/свечение шкалы кристаллов.
  - `CursorAdd.bmp` — аддитивный блик курсора.
  - `JungleFlashMask.bmp` — маска вспышек в джунглях.
  - `NewspaperLines.bmp` — текстура линий для газет.
  - `Spark.bmp`, `SpellFuzzy.bmp`, `StarParticle.bmp` — аддитивные частицы (`BlendMode::Add`).

## 3. Бинарный формат растровых шрифтов `.vfd`

Все 4 файла шрифтов в `assets/Data/Fonts/` имеют **фиксированный размер ровно `12 312` байт** (Little-Endian).

### Регистрация шрифтов и индексы (`AdditionalFonts.lst`)
| Индекс в `.vsf` (`Font <id>`) | Файл `.vfd` | Текстура `.tga` | Размер текстуры | `char_w` | `char_h` | `space_w` | `line_spacing` |
|-------------------------------|-------------|-----------------|-----------------|----------|----------|-----------|----------------|
| `0` / по умолчанию | `Font.vfd` | `Font.tga` | `256×512` | `19` | `21` | `0.4761905` | `1.380952` |
| `1` | `GemsDigitsFont.vfd` | `GemsDigitsFont.tga` | `256×32` | `15` | `20` | `0.2000000` | `0.750000` |
| `2` | `Big.vfd` | `Big.tga` | `512×512` | `31` | `38` | `0.3947369` | `1.289474` |
| `3` | `Newspaper.vfd` | `Newspaper.tga` | `256×256` | `16` | `14` | `0.2857143` | `1.571429` |

*(Порядок соответствует `AdditionalFonts.lst`: 1-я запись `GemsDigitsFont`, 2-я `Big`, 3-я `Newspaper`; базовый `Font` загружается с индексом `0`.)*

### Структура заголовка (первые 24 байта)
| Смещение | Тип | Поле | Описание |
|----------|-----|------|----------|
| `+0x00` | `u32` | `tex_w` | Ширина текстуры атласа в пикселях |
| `+0x04` | `u32` | `tex_h` | Высота текстуры атласа в пикселях |
| `+0x08` | `i32` | `char_w` | Номинальная ширина символа в пикселях |
| `+0x0C` | `i32` | `char_h` | Базовая высота символа в пикселях (масштабный коэффициент) |
| `+0x10` | `f32` | `space_w` | Ширина пробела (в долях `char_h`) |
| `+0x14` | `f32` | `line_spacing` | Базовый межстрочный шаг (в долях `char_h`) |

### Таблица глифов (`256 × 48 = 12 288` байт, начиная с `+0x18`)
Массив индексируется **байтом символа в кодировке Windows-1251 (`0x00..0xFF`)**. Каждая запись содержит 12 полей `f32` (все геометрические размеры нормализованы относительно `char_h`, UV — в диапазоне `0.0..1.0`):

| Смещение в записи | Тип | Поле | Описание |
|-------------------|-----|------|----------|
| `+0x00` | `f32` | `quad_w` | Ширина квада глифа / `char_h` |
| `+0x04` | `f32` | `quad_h` | Высота квада глифа / `char_h` |
| `+0x08` | `f32` | `bearing_x` | Горизонтальное смещение левого края / `char_h` (часто `< 0` из-за обводки) |
| `+0x0C` | `f32` | `visual_w` | Видимая ширина глифа / `char_h` |
| `+0x10` | `f32` | `right_bearing` | Правый отступ / кернинг / `char_h` |
| `+0x14` | `f32` | `advance_no_right` | Промежуточный шаг (`quad_w + bearing_x`) |
| `+0x18` | `f32` | `advance_x` | Итоговый горизонтальный сдвиг курсора / `char_h` |
| `+0x1C` | `f32` | `u0` | Левая UV-координата на текстуре |
| `+0x20` | `f32` | `v0` | Верхняя UV-координата |
| `+0x24` | `f32` | `u1` | Правая UV-координата |
| `+0x28` | `f32` | `v1` | Нижняя UV-координата |
| `+0x2C` | `f32` | `offset_y` | Вертикальное смещение от верха строки / `char_h` |

### Алгоритм отрисовки строки
1. Закодировать UTF-8 строку в байты Windows-1251: `let (cp1251_bytes, _, _) = encoding_rs::WINDOWS_1251.encode(text);`
2. Вычислить единичные масштабы:
   - `unit_w = font.char_h as f32 * char_size_x;`
   - `unit_h = font.char_h as f32 * char_size_y;`
   - `line_step = font.line_spacing * unit_h * interval;` (по умолчанию `interval = 1.0`, `char_size = (1.0, 1.0)`).
3. Разбить текст на строки по `\n` и дополнительно выполнить **перенос по словам** (word wrap), если измеренная ширина строки превышает ширину контейнера `box_w`.
4. Для каждой строки вычислить стартовый `cursor_x` по выравниванию `Alignment`:
   - `Left`: `box_x`
   - `Center`: `box_x + (box_w - line_width) * 0.5`
   - `Right`: `box_x + box_w - line_width`
5. Для каждого байта `b` в строке:
   - Если `b == 0x20` (пробел): `cursor_x += font.space_w * unit_w; continue;`
   - Взять `g = &font.glyphs[b as usize]`.
   - Позиция квада: `x = cursor_x + g.bearing_x * unit_w`, `y = line_y + g.offset_y * unit_h`.
   - Размер квада: `w = g.quad_w * unit_w`, `h = g.quad_h * unit_h`.
   - UV-прямоугольник: `(g.u0, g.v0)` → `(g.u1, g.v1)`.
   - Сдвиг: `cursor_x += g.advance_x * unit_w`.
   - Если включена тень (`Shadow`), сначала нарисовать весь символ в позиции `(x + shift_x, y + shift_y)` цветом `shadow_color`, затем основной символ.

## 4. Грамматика UI-форм `.vsf`

Все 25 форм в `assets/Data/Forms/*.vsf` описываются единым декларативным языком (регистр ключевых слов нечувствителен; `#` начинает однострочный комментарий).

### Уровень файла / формы
| Ключевое слово | Синтаксис | Описание |
|----------------|-----------|----------|
| `ScreenWidth` | `ScreenWidth 1024` | Базовая ширина экрана |
| `define` | `define NAME 150` | Именованная целочисленная константа для `ID` элементов |
| `Position` | `Position x y z` | Позиция и базовый Z формы |
| `Size` | `Size w h` | Размеры формы |
| `Color` | `Color RRGGBBAA` | Базовый цвет (hex 8 цифр; встречается и `(r,g,b,a)`) |
| `Tiling` | `Tiling { Corners ... Sides ... Background ... HTile w h VTile w h }` | 9-slice фоновая рамка модальных окон (`WinCorners.png`, `WinSides.png`, `WinBack.png`, тайлы `64×64`) |

### Блок `Element <Type> [ID <NAME|INT>] { ... }`
Типы элементов:
- **`Static`** — изображение, рамка или текст (не перехватывает клики).
- **`Button`** — интерактивная кнопка (состояния `Normal`, `Over`, `Pressed`, `Disabled`).
- **`Checkbox`** — переключатель (состояния `Normal`, `Over`, `Pressed`, `OverPressed`, `Disabled`, `PressedDisabled`; подпись рисуется справа через `NoteShift` и `SpecialNoteWidth`).
- **`Scroller`** — горизонтальный ползунок (`Options.vsf`: `ScrollerSize w h`, `WidthFactor f`, `State Normal ...`, `State Scroller ...`).

### Все поддерживаемые свойства внутри `Element`
| Свойство | Синтаксис | Описание |
|----------|-----------|----------|
| `Position` | `Position x y z` | Позиция относительно родительской формы |
| `Size` | `Size w h` | Размеры элемента / хитбокса |
| `Picture` | `Picture x y z` | Смещение внутренней картинки (например, на кнопке) |
| `PictureSize` | `PictureSize w h` | Размер внутренней картинки |
| `Texture` | `Texture "Alias"` | Алиас текстуры из `Textures.lst` |
| `TextureSize` | `TextureSize w h` | Явный размер текстуры для деления пиксельных UV (если не указан — брать фактический размер текстуры) |
| `State` | `State <Name> x0 y0 x1 y1 x2 y2 x3 y3` | **4 угла в пикселях текстуры** (верх-лев, верх-прав, низ-прав, низ-лев). Поддерживает повороты и отражения! |
| `Filter` | `Filter <Alpha\|Add\|Mul\|Screen>` | Режим смешивания элемента |
| `Color` | `Color RRGGBBAA` или `(r,g,b,a)` | Цвет-множитель спрайта |
| `Text` | `Text "строка"` | Текст элемента (несколько строк `Text` в одном элементе объединяются через `\n`) |
| `TextColor` | `TextColor (r,g,b,a)` | Цвет текста (парсер обязан допускать отсутствие пробела перед `(`!) |
| `TextState` | `TextState <Name> (r,g,b,a)` | Цвет текста для состояния кнопки/чекбокса |
| `Font` | `Font <id>` | Индекс шрифта (`0..3`) |
| `CharSize` | `CharSize sx sy` | Масштаб шрифта по осям X и Y |
| `Alignment` | `Alignment Left\|Center\|Right` | Горизонтальное выравнивание текста |
| `Interval` | `Interval f` | Множитель межстрочного интервала |
| `NoteShift` | `NoteShift x y z` | Смещение текста подписи у `Checkbox` |
| `SpecialNoteWidth` | `SpecialNoteWidth w` | Ширина области текста подписи у `Checkbox` |
| `ZOrder` | `ZOrder f` | Локальный приоритет глубины внутри формы |
| `Interrupt` | `Interrupt <int>` | Идентификатор логической группы / страницы / динамического поля (например, страницы `1`/`2` в `Help.vsf`, слоты товаров в `Shop.vsf`, динамические счётчики в `Quest.vsf` и `Statistics.vsf`) |

> **Особенность `State`:** UV-координаты каждой из 4 вершин вычисляются как `(x_k / tex_w, y_k / tex_h)`. Поскольку заданы все 4 угла по отдельности, отрисовка должна использовать 4-вершинный квад (2 треугольника), а не упрощённый `source: Rect` — иначе повернутые фрагменты (например, боковые рамки или уголки) отобразятся неверно.

## 5. Вспомогательные текстовые таблицы

### `assets/Data/CapsAnimation.dat`
Описывает атласы спрайтов фишек и плиток мини-игры `Memory`:
```text
TextureSize 256 256
Frame 0 0 0 78 78
Track (0)
```
- **Первые 8 блоков** — фишки для `Caps.png` (`256×256`, кадры `78×78` с шагом `80` пикселей): индексы `0..6` (7 цветов) и `7` (стальная фишка / доп. кадр; отдельная текстура стали `SteelCapsT.png`).
- **9 блоков после `# mem`** — анимация переворота плиток мини-игры `Memory` на атласах `MemCaps1.tga`, `MemCaps2.tga`, `MemCaps3.tga` (плюс версии подсветки `*_l.tga`). Каждая плитка размером `84×84` имеет 3 кадра (закрыта → ребро → открыта), последняя — 2 кадра.

### `assets/Data/Txt/Strings.txt`
Состоит из двух секций:
- **`Strings`** — именованные локализованные строки `IDS_*` (с `%d` / `%s` подстановками). Ключевые группы:
  - Сообщения комбо (`IDS_COMBO1..4_STRING`), `IDS_SCOREFRENZY_STRING`, `IDS_BONUSSTAR_STRING`, `IDS_NOMOVES_STRING`.
  - Прогресс уровня (`IDS_QUESTLEVEL_STRING`, `IDS_SEC_STRING`, `IDS_LEVELCOMPLETE_STRING`, `IDS_PENALTY_STRING`).
  - Мини-игры (`IDS_BONUSLEVEL_STRING`, `IDS_ROUND_STRING`, `IDS_CLICKTHEMALL_STRING`, `IDS_WHERE_STRING`, `IDS_RIGHT_STRING`, `IDS_MISS_STRING`, `IDS_CATCH_STRING`, сообщения об успехе/провале).
  - Профили и диалоги (`IDS_WELCOME_STRING`, `IDS_CREATENEWPLAYER_STRING`, `IDS_ENTERSIZEHINT_STRING`, `IDS_NAMEENTERERROR1/2_STRING`, `IDS_DELETEPROFILEWARNING_STRING`, `IDS_QUESTWILLLOST_STRING`, `IDS_NORMAL_STRING`, `IDS_HARD_STRING`).
  - Обучение (`IDS_TUTORIALBASE_STRING` .. `IDS_TUTORIALBONUS*`).
  - Имена цветов в именительном и родительном падежах (`IDS_COLOR0..6_STRING`, `IDS_SCOLOR0..6_STRING`) — для подстановки в подсказки тотемов.
  - Имена рекордов по умолчанию (`IDS_HIGHNAME1..10_STRING`).
- **`VSF`** — англоязычные запасные/ключевые строки для элементов `.vsf`. **При русском интерфейсе приоритет имеют строки из самих `.vsf` (они уже локализованы на русский)!**

### `assets/Data/Txt/Shop.txt`
Блоки с заголовками `# <ItemName> <level> <button>`:
- `<ItemName>`: `Violet`, `White`, `Blue`, `Yellow`, `Orange`, `Red`, `Timer`, `Sandbox`, `Gem`, `Green`, `TNT`, `Score`, `Flash`, `Time`, `Solidarity`, `Adviser`.
- `<level>`: `-1` (заблокирован), `0` (не куплен / базовый), `1..4` (текущий уровень улучшения).
- `<button>`: `-` (наведение на кнопку минус), пусто (наведение на карточку предмета), `+` (наведение на кнопку плюс).

### `assets/Data/Txt/Trophies.txt`
24 записи подряд, разделённые строками `#`. Каждая запись состоит из **двух строк**:
1. Название трофея (например, `Бронзовое Комбо`).
2. Описание условия получения (например, `Максимальная длина комбо - 6`).

Порядок записей в файле строго соответствует 9 категориям:
- 2 записи Календаря (`Silver`, `Gold`) + 7 категорий по 3 тира (`Bronze`, `Silver`, `Gold`) + 1 запись `Совершенство` (2 + 6×3 + 1 + 3 = **24**).

### `assets/Data/Txt/Story.txt`
42 текстовых блока дневника исследовательницы, разделённые строками `#` — отображаются на сюжетных экранах/в паузах между уровнями и эпизодами.
