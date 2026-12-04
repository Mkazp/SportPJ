# Accounts API — инструкция для разработчицы фронтенда

## Что передать

Импортируйте в Postman:

- `postman/Smart-Strength-Accounts.postman_collection.json` — все 9 операций, тела запросов, автоматическое сохранение токенов и Examples.
- `postman/Smart-Strength-Development.postman_environment.json` — окружение с пустыми токенами и `baseUrl=http://localhost:18081` для SSH-туннеля.

Точная схема API: `contracts/accounts.openapi.yaml`. Маршруты Workout Service в отдельном `contracts/workouts-profile.contract.md` являются предложением, ещё не реализованы в Accounts.

Examples в коллекции составлены по текущему коду: это иллюстрации для вёрстки и обработки состояний, не запись реальных ответов сервера. `EXAMPLE_ONLY_*` не являются действительными токенами. Их можно смотреть без доступа к серверу; нажатие Send выполняет настоящий запрос.

## Текущее состояние сервера и доступ

По предоставленному скриншоту сервер вернул HTTP 200 на `/api/v1/health/ready`. Это подтверждает готовность процесса и соединение с PostgreSQL на момент проверки. Live-вход через Telegram, refresh и изменения профиля в этой сессии ещё не проверялись.

API на VPS опубликован на `127.0.0.1:8081`. Из интернета адрес `http://2.27.46.152:8081` напрямую недоступен. Сам импорт Postman не открывает сетевой доступ.

Владелец сервера может проверить API со своего Windows-компьютера, открыв отдельное CMD/PowerShell:

```text
ssh -N -L 18081:127.0.0.1:8081 root@2.27.46.152
```

Окно должно оставаться открытым. Настольный Postman обращается к `http://localhost:18081`. Для другого разработчика используйте отдельный SSH-доступ с разрешённым forwarding, настроенный администратором, либо общий HTTPS-домен API. Пароль root в пакет не входит и для разработки фронтенда передаваться не должен. Туннель владельца на его компьютере не создаёт доступ на компьютере разработчицы.

Для настоящей Telegram Mini App на телефоне нужен публичный HTTPS API, доступный с устройства, и HTTPS-адрес самого фронтенда. `localhost` внутри телефона относится к телефону, а не к VPS или ноутбуку.

## Настройка Postman

1. Откройте Import и выберите оба JSON-файла. Можно перетащить их в окно Postman.
2. Выберите окружение **Smart Strength Development**.
3. Для туннеля оставьте `baseUrl=http://localhost:18081`. После настройки HTTPS укажите настоящий `https://...` без завершающего `/`.
4. Выполните **Проверка состояния → Готовность сервиса**: ожидается 200 и `{"status":"ready","service":"accounts-service"}`.
5. Для просмотра контрактов раскройте сохранённые Examples под запросами. JWT в примерах не работает, но структуры ответов доступны сразу.
6. Для live-тестов получите свежий `window.Telegram.WebApp.initData` в Mini App того же бота и вставьте его только в локальную переменную `initData`.
7. Выполните **Авторизация → Вход через Telegram**. Скрипт сохранит access/refresh-токены в активном окружении после успешного ответа.
8. Проверьте профиль и тренировочные параметры; затем refresh; logout выполняйте последним. Не запускайте всю коллекцию в исходном порядке Runner: logout расположен в папке авторизации до профилей.

Доступ к серверу не требуется для написания компонентов по Examples. Без Mini App невозможно получить настоящий Telegram initData; произвольный Telegram ID или токен бота в поле initData не подходят.

## Реализованные операции

Все пути начинаются с `/api/v1`. Защищённые запросы требуют `Authorization: Bearer <accessToken>`. В запросах JSON нужен `Content-Type: application/json`.

| Метод и путь | Тело | Ответ |
|---|---|---|
| POST `/auth/telegram` | `{ "initData": "исходная строка Telegram" }` | 200: токены, `isNewUser`, `user` |
| POST `/auth/refresh` | `{ "refreshToken": "текущий токен" }` | 200: новая пара токенов |
| POST `/auth/logout` | `{ "refreshToken": "текущий токен" }` + Bearer | 204, без тела |
| GET `/users/me` | —, Bearer | 200: текущий профиль |
| PATCH `/users/me` | `{ "displayName": "Спортсмен" }`, Bearer | 200: текущий профиль после изменения |
| GET `/users/me/training-profile` | —, Bearer | 200: параметры, `userId`, `updatedAt` |
| PUT `/users/me/training-profile` | Набор параметров, Bearer | 200: сохранённый набор |
| GET `/health/live` | — | 200: `{status,service}` |
| GET `/health/ready` | — | 200 или 503: `{status,service}` |

JSON-поля используют camelCase, даты — UTC ISO 8601, UUID передаются строками. Пользователь выбирается сервером по JWT, передавать userId для изменения чужого профиля нельзя.

## Авторизация из фронтенда

Страница должна подключить Telegram WebApp SDK и открываться через настроенного бота. Минимальный пример первого вызова (переменная `API_BASE_URL` задаётся конфигурацией фронтенда):

```javascript
const initData = window.Telegram?.WebApp?.initData;
if (!initData) throw new Error('Откройте приложение через Telegram');

const response = await fetch(`${API_BASE_URL}/api/v1/auth/telegram`, {
  method: 'POST',
  headers: { 'Content-Type': 'application/json' },
  body: JSON.stringify({ initData }),
});
const data = await response.json();
if (!response.ok) throw new Error(data.error?.message ?? 'Ошибка входа');

// Передайте пару токенов в менеджер сессии приложения.
const { accessToken, refreshToken } = data;
const meResponse = await fetch(`${API_BASE_URL}/api/v1/users/me`, {
  headers: { Authorization: `Bearer ${accessToken}` },
});
if (!meResponse.ok) throw new Error('Не удалось загрузить профиль');
const me = await meResponse.json();
```

Bot token, JWT_SECRET и пароль БД не входят в конфигурацию фронтенда и не требуются Postman. initData передаётся как есть; `initDataUnsafe` для авторизации не используется. По умолчанию TTL initData — 600 секунд, access JWT — 900 секунд, refresh — 30 дней.

На 401 защищённого запроса выполните один refresh, сохраните ОБА новых токена и повторите исходный запрос один раз. При нескольких одновременных 401 объединяйте refresh в один общий Promise: старый refresh-токен одноразовый. На 401 от самого refresh завершайте локальную сессию и предлагайте повторный вход. Не допускайте бесконечного цикла повторов.

Схема хранения refresh-токена на клиенте требует отдельного решения: текущий API возвращает его в JSON, HTTP-only cookie не используется. Для первой интеграции храните токены в памяти сессии; если нужна персистентность, согласуйте её с учётом XSS-риска. Не выводите токены/initData в console или аналитику.

## Поля для экранов

`GET /users/me` возвращает `id`, `telegramId`, `displayName`, `avatarUrl`, `trainingProfileCompleted`, `createdAt`. Здесь нет `username`: он есть в `user` ответа входа. Аватар может быть null — нужен запасной вариант в UI.

В тренировочном профиле все семь значений могут быть null. `trainingProfileCompleted=true` только при заполнении всех семи. PUT — полная замена: передавайте весь сохраняемый набор, иначе отсутствующие поля очистятся.

| Поле | Ограничения |
|---|---|
| `age` | Целое 14–100 или null |
| `sex` | `male`, `female`, `other` или null |
| `heightCm` | Целое 100–250 или null |
| `weightKg` | JSON-число 20–400 или null; хранится в БД с 2 знаками после запятой |
| `experienceLevel` | `beginner`, `intermediate`, `advanced` или null |
| `goal` | `build_muscle`, `gain_strength`, `lose_weight`, `general_fitness` или null |
| `workoutsPerWeek` | Целое 1–7 или null |

Имя редактируется отдельно через PATCH; после trim оно должно содержать 1–128 символов. Не отправляйте серверные поля обратно в PATCH/PUT: неизвестные поля отклоняются.

## Обработка ошибок

Типичный ответ бизнес-валидации, HTTP 422:

```json
{
  "error": {
    "code": "VALIDATION_ERROR",
    "message": "Недопустимые данные",
    "details": { "age": "must be between 14 and 100" }
  }
}
```

В текущем коде `details` — объект `имяПоля → причина`, а не `{field: ...}`. Используйте ключи для подсветки полей. 400 означает неверный JSON/тип/перечисление/неизвестное поле, 401 — отсутствие или недействительность авторизации, 403 при входе — заблокированный аккаунт, 404 — ресурс отсутствует, 500 — серверная ошибка. У health/ready при 503 отдельный формат `{status,service}`.

Logout возвращает 204: не вызывайте `response.json()` для пустого тела. Очистите клиентские токены. Уже выпущенный JWT может работать до exp, поскольку blacklist отсутствует.

## CORS и согласование адресов

Сейчас на сервере разрешён origin `http://localhost:5173`. Для другого адреса фронтенда владелец сервера должен изменить `CORS_ALLOWED_ORIGINS` и пересоздать контейнер API. Postman не проверяет браузерный CORS, поэтому его успешный ответ не доказывает доступ из браузера. Для текущей версии согласуйте один точный origin: обработчик при списке origins оставляет последнее значение.

Для публичного фронтенда нужен HTTPS API: HTTPS-страница не должна обращаться к HTTP API. Настройка DNS/HTTPS остаётся отдельным шагом; публичный адрес пока не подтверждён.

Что согласовать перед live-интеграцией: домен API, origin фронтенда, бот/URL Mini App, доступ для тестового аккаунта и стратегия хранения токенов. Активная программа, силовые показатели, история и округление весов потребуют Workout Service — готовых маршрутов для них в этой коллекции нет.

Справка: [импорт Postman](https://learning.postman.com/docs/getting-started/importing-and-exporting/importing-data/), [Examples в Postman](https://learning.postman.com/docs/use/send-requests/response-data/examples/), [Telegram initData](https://core.telegram.org/bots/webapps#validating-data-received-via-the-mini-app).
