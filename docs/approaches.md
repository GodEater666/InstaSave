# Подходы к скачиванию публичных видео Instagram без авторизации

Документ описывает три технических пути, их реализацию на Windows и Android,
а также оценку стабильности. Все подходы предполагают работу **без авторизации**:
никаких логинов, паролей и cookies.

---

## Подход A — yt-dlp без cookies

### Суть
Встроить бинарник `yt-dlp` и вызывать его как дочерний процесс (Windows)
или через библиотеку `youtubedl-android` (Android), явно исключая использование cookies.

### Ключевые флаги (важно!)
```text
--ignore-config      # не читать пользовательский конфиг (в нём могут быть cookies)
--no-cache-dir       # не кэшировать
--no-playlist        # только один объект
--newline            # прогресс отдельными строками (удобно парсить)
--no-part
--merge-output-format mp4
-f "bv*+ba/b[ext=mp4]/b"
```
Мы **никогда** не передаём `--cookies` и `--cookies-from-browser`, поэтому
yt-dlp не сможет использовать cookies, даже если они есть в системе.

### Windows (Rust)
Обёртка [`core/src/ytdlp/mod.rs`](../core/src/ytdlp/mod.rs) запускает `yt-dlp.exe`
через `tokio::process::Command`, парсит прогресс и обрабатывает коды возврата.

### Windows (альтернатива, C#)
```csharp
var psi = new ProcessStartInfo(ytdlpPath) { RedirectStandardOutput = true, UseShellExecute = false };
foreach (var a in new[] {
    "--ignore-config", "--no-warnings", "--no-playlist", "--no-cache-dir",
    "--newline", "--no-part", "--merge-output-format", "mp4",
    "-f", "bv*+ba/b[ext=mp4]/b", "-o", outputTemplate, url })
    psi.ArgumentList.Add(a);
// cookies НЕ добавляем — принципиально.
```

### Android (Kotlin)
Библиотека `yausername/youtubedl-android` (бандлит Python + yt-dlp). См.
[`ui-android/app/src/main/java/com/instasave/download/YtDlpRunner.kt`](../ui-android/app/src/main/java/com/instasave/download/YtDlpRunner.kt).

### Плюсы
* Максимальная поддержка форматов, включая раздельные DASH-потоки 1080p+.
* Обновляется сообществом — быстро чинят изменения Instagram.
* Уже умеет корректно работать с embed и разными endpoint.

### Минусы / риски
* **Instagram всё чаще требует cookies даже для публичных Reels** → падение до login-wall.
* Размер бинарника (Windows ~30 МБ + Python-рантайм на Android).
* Юридически/этически — нейтрален, пока используется только для публичного контента.

### Оценка стабильности
**60–75 %** успешных попыток на публичном контенте (зависит от региона/частоты запросов).

---

## Подход B — Прямой парсинг HTML/JSON публичной страницы

### Суть
Запрашивать публичные endpoint-ы с заголовками мобильного браузера и извлекать
прямой `video_url` из встроенного JSON.

### Используемые endpoint-ы (по приоритету)
1. **Embed (самый стабильный без входа):**
   `https://www.instagram.com/reel/{shortcode}/embed/captioned/`
   Возвращает HTML со встроенным JSON, содержащим `video_url`, `display_url`,
   `video_versions[]`.
2. **Основная страница (OG-теги):**
   `https://www.instagram.com/reel/{shortcode}/`
   `<meta property="og:video" content="...">`
3. **`?__a=1&__d=dis`** — часто теперь отдаёт login-wall; используем как последний шанс.

### Заголовки (мобильный браузер)
```text
User-Agent: Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X)
            AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1
Accept-Language: en-US,en;q=0.9
```

### Реализация
* **Rust (общее ядро):** [`core/src/parser/instagram.rs`](../core/src/parser/instagram.rs)
* **Android (Kotlin):** [`InstagramParser.kt`](../ui-android/app/src/main/java/com/instasave/parser/InstagramParser.kt)

### Плюсы
* Полностью локально, быстро, без внешних бинарников.
* Прозрачный и предсказуемый код.
* Не требует Python.

### Минусы / риски
* **Login-wall:** Instagram всё чаще отдаёт экран входа вместо контента.
* Разметка меняется — нужна постоянная поддержка.
* Редко отдаёт DASH-манифест → обычно progressive MP4 (часто ≤720p).

### Оценка стабильности
**40–60 %** (для постов-фото — выше, для Reels — ниже из-за login-wall).

---

## Подход C — Сторонний API-сервис

### Суть
Делегировать извлечение внешнему сервису, например
**Apify Instagram Video Downloader** (заявлен «no login, no cookies»).

### Плюсы
* Высокая стабильность, сервис сам борется с изменениями Instagram.
* Простая интеграция (HTTP + ключ).

### Минусы
* **Платно** (кредиты), есть лимиты.
* **Приватность:** целевой URL уходит третьей стороне.
* Зависимость от чужого SLA и политики.

### Оценка стабильности
**85–95 %**, но ценой приватности и денег.

---

## Итоговая рекомендация

Для MVP выбираем **гибрид A + B**:

```text
1) Попытка через yt-dlp (без cookies)         → покрывает большинство случаев
2) Если не удалось → embed-страница (B)        → дешёвый fallback
3) Если не удалось → OG-теги (B)               → последний шанс
4) Если везде login-wall → честное сообщение   → "требует входа, скачать нельзя"
```

Это даёт лучший баланс приватности, стоимости и стабильности.
Подход C подключается позже как опциональный плагин.
