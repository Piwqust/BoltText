<div align="center">

<img src="docs/media/icon.png" width="132" vspace="10" alt="">

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/media/logo-dark.svg"><img src="docs/media/logo-light.svg" width="330" alt="BoltText"></picture>

**Сразу открывает любой текстовый файл и показывает Markdown готовым.**<br>
Редактор для Windows, macOS и Linux, написан на Rust.

[Скачать](https://github.com/Piwqust/BoltText/releases/latest) · [Что нового](CHANGELOG.ru.md) · [In English](README.md)

</div>

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/media/window-dark.png"><img src="docs/media/window-light.png" width="100%" alt="Окно BoltText: текст Markdown в готовом виде, рядом папка, и у каждого типа файлов свой значок."></picture>

## Видна страница, а не разметка

Markdown правится сразу в готовом виде, как в [MarkText](https://github.com/marktext/marktext), у которого взята идея. Знаки разметки появляются только там, где стоит курсор. Второе окно с просмотром не нужно.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/media/marks-dark.webp"><img src="docs/media/marks-light.webp" width="100%" alt="Курсор идёт по предложению. Звёздочки вокруг жирного слова появляются, когда он подходит, и исчезают, когда уходит."></picture>

Таблицы, задачи, сноски, картинки и код на 180 языках работают сразу. Формулы и схемы Mermaid, PlantUML, flowchart, sequence и Vega-Lite программа рисует сама, без браузера и интернета.

- `/` в пустом абзаце показывает список блоков.
- Над выделенным текстом появляется панель оформления.
- У таблиц, картинок и ссылок свои инструменты, прямо рядом с ними. Таблицу можно отсортировать, а ячейки из Excel — вставить в неё.
- `[[` находит заметку по имени, ссылки в никуда отмечены, а `Ctrl+Alt+B` показывает, кто ссылается на открытый файл.
- Текст из браузера и Word вставляется как Markdown.
- `Ctrl+E` показывает исходник.

## Любой текстовый файл

Заметки, код, логи, субтитры, настройки программ, письмо 1996 года. Кодировка определяется сама: UTF-8, UTF-16, кодовые страницы Windows и DOS, KOI8-R, Shift JIS, GB18030 и другие. **При сохранении всё, чего вы не касались, остаётся прежним**: кодировка, метка BOM, каждый перевод строки. Файл, который оказался не текстом, показан как байты.

| Файл | Первые страницы | Файл целиком | Кадр при прокрутке |
| --- | --- | --- | --- |
| Журнал 643 МБ, 5,7 млн строк | 0,07 с | 0,14 с | 1,5 мс |
| JSON 161 МБ в одну строку | 0,07 с | 0,08 с | 1,4 мс |
| Markdown 12 МБ | 0,07 с | 0,2 с | 1,5 мс |
| Markdown 1 МБ с формулами и схемами | 0,04 с | 0,04 с | 0,9 мс |

<sub>Декабрь 2026, Windows 11, Core i9-14900K. Как измеряется и почему быстро: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) (на английском).</sub>

После закрытия окна программа остаётся в памяти и занимает 1,6 МБ. Поэтому следующий файл появляется на экране быстрее, чем за десятую долю секунды. Ожидание можно отключить.

## Видно, что за файл

У каждого типа файлов свой значок, и расширение на нём отмечено маркером. Цвет подсказывает, что внутри: зелёный — Markdown, жёлтый — тексты, синий — данные и настройки, сиреневый — код. Значки есть в окне программы, а в Windows и macOS и в ваших папках: на файлах, которые открывает BoltText.

<img src="docs/media/files.png" width="100%" alt="Значки файлов: белые страницы с полосой маркера, а на полосе расширение: md, txt, log, json, py и другие.">

## Ничего не теряется

Окно можно закрыть в любой момент: сохранять не обязательно, вопросов не будет. При следующем запуске вернутся вкладки, несохранённые правки и место, где вы остановились. Если открытый файл изменит другая программа, BoltText спросит, чью версию оставить.

## Ничего лишнего

Вокруг текста нет кнопок. Значки файлов, поиска, оглавления и тем всплывают, когда указатель подходит к левому краю окна. Любую команду можно найти по `F1`.

Тем 25, и выбирать их можно рядом с собственным текстом: наведите указатель, и окно примерит тему.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/media/themes-dark.png"><img src="docs/media/themes-light.png" width="100%" alt="Справа темы в виде маленьких страниц. Текст рядом с ними одет в ту, на которую наведён указатель."></picture>

## Установка

| Система | |
| --- | --- |
| **Windows** 10 (1809) и новее | [`bolttext-setup.exe`](https://github.com/Piwqust/BoltText/releases/latest/download/bolttext-setup.exe) или [архив](https://github.com/Piwqust/BoltText/releases/latest/download/bolttext-windows-x64.zip), который не нужно устанавливать |
| **macOS** 11 и новее, Apple Silicon и Intel | [`bolttext-macos-universal.dmg`](https://github.com/Piwqust/BoltText/releases/latest/download/bolttext-macos-universal.dmg) |
| **Linux**, x86_64 и arm64, Wayland и X11 | AppImage, `.deb`, `.rpm` или `.tar.gz` на [странице выпуска](https://github.com/Piwqust/BoltText/releases/latest) |

Первый запуск, назначение программой для текстовых файлов и возврат: [docs/INSTALL.md](docs/INSTALL.md) (на английском).

Из терминала `bolttext заметки.md` открывает файл в уже открытом окне, а `bolttext app.log --line 120` переходит к строке.

## Полезные клавиши

| | |
| --- | --- |
| `F1` | любая команда по названию |
| `Ctrl+P` | файл из папки по названию |
| `Ctrl+F`, `Ctrl+Shift+F` | поиск в тексте и во всех файлах папки |
| `Ctrl+J`, `Ctrl+K` | файлы, оглавление |
| `Ctrl+E` | готовый вид или исходник |
| `Alt` и щелчок, `Alt+J` | ещё один курсор, следующее такое же слово |
| `Ctrl` и щелчок | открыть ссылку, рассмотреть картинку или схему |

На Mac вместо `Ctrl` нажимайте `⌘`. Любое сочетание меняется в настройках.

## Чего нет

- Картинок из интернета: вместо них рамка с адресом. BoltText не выходит в сеть.
- Для экспорта в Word, OpenDocument, EPUB и LaTeX нужен [Pandoc](https://pandoc.org). HTML работает без него, PDF — с любым браузером семейства Chrome.
- Таблицы, написанные на HTML, видны исходником.

## Сборка

```sh
git clone https://github.com/Piwqust/BoltText
cd BoltText
cargo run --release -p bolttext
```

Что нужно для сборки на каждой системе: [docs/BUILDING.md](docs/BUILDING.md). Как помочь: [CONTRIBUTING.md](CONTRIBUTING.md) (оба на английском).

## Благодарности

[MarkText](https://github.com/marktext/marktext) — за идею и набор функций; его кода здесь нет. [GPUI](https://www.gpui.rs) из редактора Zed — за окно, которое рисует видеокарта. Остальные перечислены в [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

BoltText бесплатный, лицензия [MIT](LICENSE).
