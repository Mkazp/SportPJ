# Postman: импорт и проверка вызовов

Для передачи API разработчице используйте [инструкцию интеграции](frontend-integration.md) и окружение `postman/Smart-Strength-Development.postman_environment.json`. В коллекцию добавлены иллюстративные Examples; их просмотр не выполняет запрос к серверу.

## 1. Запустите API

Для локальной проверки запустите Docker Desktop, откройте PowerShell в корне проекта и выполните:

```powershell
Copy-Item .env.example .env
notepad .env
# Укажите свой пароль БД, настоящий TELEGRAM_BOT_TOKEN и случайный JWT_SECRET.
docker compose --env-file .env -f infrastructure/compose.yaml up -d --build
docker compose --env-file .env -f infrastructure/compose.yaml ps
```

Если `.env` уже настроен, повторно копировать шаблон не нужно. Для сервера сначала выполните [инструкцию VPS](vps-deployment.md).

## 2. Импортируйте два файла

1. Откройте настольный Postman и рабочее пространство. Найдите **Import** (в новых версиях — **Use resources or import → Import**). Также можно перетащить файлы в окно Postman.
2. Выберите `postman/Smart-Strength-Accounts.postman_collection.json` и `postman/Smart-Strength-Local.postman_environment.json`. Подтвердите импорт.
3. В Collections появится коллекция **Smart Strength Accounts**, в Environments — окружение **Smart Strength Local**. Выберите это окружение в переключателе активного окружения.
4. Откройте окружение и задайте `baseUrl` без завершающего `/`:

| Где запущен API | `baseUrl` |
|---|---|
| На вашем компьютере | `http://localhost:8081` |
| На VPS через SSH-туннель из инструкции | `http://localhost:18081` |
| На VPS с доменом и HTTPS | `https://accounts.example.com` — замените своим доменом |

Переменные `accessToken`, `refreshToken`, `initData` изначально пустые. Значения секретов держите локально; не публикуйте заполненное окружение и не отправляйте его в общий workspace. Маскировка значения сама по себе не предотвращает его синхронизацию.

Для готовых запросов достаточно коллекции и окружения. `contracts/accounts.openapi.yaml` можно импортировать отдельно для просмотра схем; при генерации новой коллекции из OpenAPI в ней не будет скриптов сохранения токенов из поставляемой коллекции.

## 3. Проверьте доступность без авторизации

Откройте папку **Проверка состояния** и отправьте **Проверка процесса**, затем **Готовность сервиса** кнопкой Send.

```http
GET {{baseUrl}}/api/v1/health/ready
```

Ожидается HTTP **200**:

```json
{"status":"ready","service":"accounts-service"}
```

Во вкладке результатов тестов (**Test Results**, расположение зависит от версии) должны пройти assertions. Если соединения нет — проверьте контейнеры, адрес и SSH-туннель. HTTP 503 у readiness означает недоступность БД.

## 4. Получите настоящий Telegram initData

Нужны бот и работающая страница Mini App. Этот репозиторий содержит backend; одной установки API недостаточно для получения Telegram initData.

1. Укажите токен своего бота в `TELEGRAM_BOT_TOKEN` на сервере. Настройте HTTPS-адрес существующего фронтенда Mini App через BotFather (например, меню бота/Web App).
2. Откройте Mini App через этого же бота в Telegram. Обычное открытие страницы в браузере не создаёт подписанный Telegram payload.
3. Во время разработки получите исходную строку `window.Telegram.WebApp.initData`: через отладчик WebView, доступный вашему клиенту Telegram, либо временный локальный элемент копирования на странице разработки. Страница должна подключать Telegram WebApp SDK. Не отправляйте строку в логи и чужие сервисы.
4. Скопируйте строку целиком, без изменений, и вставьте её в локальную переменную окружения Postman `initData`. Не используйте `initDataUnsafe` и не декодируйте/собирайте строку заново.
5. Отправьте запрос входа сразу: по умолчанию срок действия initData — 600 секунд. Если истёк, заново откройте Mini App и получите свежую строку.

## 5. Войдите и сохраните токены

В папке **Авторизация** откройте **Вход через Telegram**. Body → raw → JSON:

```json
{"initData":"{{initData}}"}
```

Нажмите Send. Ожидается HTTP **200**, поля `accessToken`, `refreshToken`, `tokenType`, `expiresIn`, `isNewUser`, `user`. Скрипт запроса автоматически запишет два токена в активное окружение. При первом входе `isNewUser=true`; при повторном — `false` с тем же `user.id`.

HTTP 401: проверьте свежесть строки, совпадение бота с `TELEGRAM_BOT_TOKEN`, часы сервера и отсутствие изменений payload. Произвольный `telegramId` не позволяет войти.

## 6. Проверьте защищённые запросы

Выполняйте запросы по порядку; **Выход** запускайте последним. Запуск всей коллекции Runner в порядке файлов сначала выполнит logout, что неудобно для проверки сессий.

1. **Профиль → Мой профиль**: HTTP 200, ваш `id`, `displayName`, флаг `trainingProfileCompleted`.
2. **Профиль → Изменить имя**: PATCH с `{"displayName":"Иван"}`; HTTP 200 с новым именем.
3. **Тренировочный профиль → Заменить параметры**: PUT с телом ниже; HTTP 200 с `userId` и `updatedAt`.
4. **Профиль → Мой профиль** повторно: `trainingProfileCompleted=true`.

```json
{
  "age": 24,
  "sex": "male",
  "heightCm": 180,
  "weightKg": 78.5,
  "experienceLevel": "intermediate",
  "goal": "build_muscle",
  "workoutsPerWeek": 3
}
```

Защищённые запросы уже настроены: Authorization → Bearer Token → `{{accessToken}}`. Вставлять слово Bearer в саму переменную не нужно. PUT полностью заменяет набор: пропущенные поля становятся `null`. Проверка имени сравнивает ответ с отправленным значением после trim, поэтому пример можно менять.

## 7. Проверьте обновление, выход и ошибки

| Проверка | Ожидаемый результат |
|---|---|
| GET `/users/me` с Authorization → No Auth | 401 |
| PUT тренировочного профиля с `{"age":13}` | 422, `error.code=VALIDATION_ERROR` |
| PATCH `/users/me` с `{"telegramId":123}` | 400, защищённое поле не изменится |
| Обновить токены с текущим `refreshToken` | 200, скрипт сохранит новую пару |
| Повторить обновление со старым refresh-токеном | 401 |
| Выход с новым access-токеном и текущим refresh-токеном | 204, пустое тело |
| Обновление с отозванным refresh-токеном | 401 |

Для проверки старого токена до обновления сохраните его локально, затем подставьте в отдельную копию запроса. Скрипты исходной коллекции ожидают успешные ответы; для отрицательных проверок копируйте запрос и меняйте assertions на ожидаемый код. После logout уже выпущенный access JWT может работать до истечения 900 секунд — blacklist не реализован.

## 8. Пример вызова без Postman

На Windows в PowerShell, когда API уже запущен:

```powershell
$baseUrl = 'http://localhost:8081'
Invoke-RestMethod "$baseUrl/api/v1/health/live"
$initData = Read-Host 'Вставьте свежий Telegram.WebApp.initData'
$body = @{ initData = $initData } | ConvertTo-Json -Compress
$login = Invoke-RestMethod -Method Post -Uri "$baseUrl/api/v1/auth/telegram" -ContentType 'application/json' -Body $body
$headers = @{ Authorization = "Bearer $($login.accessToken)" }
Invoke-RestMethod -Uri "$baseUrl/api/v1/users/me" -Headers $headers
```

Для VPS замените `baseUrl` на HTTPS-домен или `http://localhost:18081` при активном туннеле. Не выводите весь `$login` в общие журналы: там находятся токены.

Источники: [импорт Postman](https://learning.postman.com/docs/getting-started/importing-and-exporting/importing-data/), [Telegram Mini Apps и проверка initData](https://core.telegram.org/bots/webapps#validating-data-received-via-the-mini-app).
