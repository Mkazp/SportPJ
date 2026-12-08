# Smart Strength — сервис аккаунтов

Обновление V2 для маркетплейса: V1 сохранён; добавлены `/api/v2/auth/*`, `/api/v2/users/me`, `/api/v2/users/me/training-profile`, профиль автора и служебная introspection. Для интеграции задайте ACCOUNTS_SERVICE_KEY (>=32 байт) одинаковым в Accounts/Marketplace. Общие инструкции — [архитектура маркетплейса](../../../marketplace-service/docs/marketplace-architecture.md), [Accounts V2 OpenAPI](../../../marketplace-service/contracts/accounts-v2.openapi.json). JWT_SECRET маркетплейсу не передаётся. CORS теперь корректно поддерживает несколько origins и `*` для разработки.

REST-сервис на Rust/Axum хранит Telegram-идентификатор, аккаунт, серверные refresh-сессии, профиль и исходные персональные/тренировочные параметры. Программы, упражнения, силовые результаты, история тренировок и округление весов принадлежат Workout Service.

Практические инструкции: [Postman и тестовые вызовы](../../docs/postman-guide.md), [установка на VPS](../../docs/vps-deployment.md), [описание API и БД](../../docs/accounts-service-api.md).

## Архитектура и паттерны

- `domain` — модели, перечисления, бизнес-ограничения и ошибки без Axum/SQLx.
- `application/AuthService` — вход, идемпотентная регистрация, выпуск токенов, обновление и завершение сессий.
- `application/ProfileFacade` — паттерн Facade: объединяет чтение пользователя и тренировочного профиля, вычисляет заполненность и проверяет изменения.
- `ports` — интерфейсы репозитория, проверки Telegram и JWT. Dependency Injection через конструкторы позволяет подменять зависимости в тестах.
- `adapters/telegram/TelegramAuthAdapter` — паттерн Adapter: проверяет внешний формат Telegram и преобразует подтверждённые данные во внутреннюю модель.
- `adapters/postgres/PostgresAccountRepository` — паттерн Repository: параметризованные SQL-запросы и транзакции.
- `adapters/http` — маршруты, DTO, извлечение Bearer JWT и преобразование ошибок в JSON.

Регистрация использует транзакцию: `INSERT ... ON CONFLICT DO NOTHING`, затем чтение отдельным запросом. Уникальность `telegram_id` обеспечивает единственную запись при конкурентных первых входах. При регистрации создаётся пустая строка `training_profiles`. Повторный вход обновляет Telegram username/avatar, сохраняя выбранное пользователем имя.

Refresh-токен содержит 256 случайных бит; в БД хранится только SHA-256-хеш. Ротация выполняется одним условным `UPDATE ... RETURNING`: из двух конкурентных обновлений старого токена проходит одно. Logout отзывает указанную сессию; выданные JWT действуют до `exp`.

## Профиль и данные

Таблицы: `users`, `training_profiles` (один к одному) и `auth_sessions` (много к одному). Внешние ключи используют `ON DELETE CASCADE`. Поля и ограничения описаны в [справочнике](../../docs/accounts-service-api.md); схема задаётся [миграцией](migrations/202611220001_create_accounts.sql).

Профиль заполнен, когда все семь параметров имеют значения: возраст, пол, рост, вес, опыт, цель, частота тренировок. PUT заменяет весь набор: отсутствующее поле или JSON `null` очищает значение. Возраст: 14–100; рост: 100–250 см; вес: 20–400 кг; тренировки: 1–7 в неделю. PATCH аккаунта допускает только `displayName`, непустое после удаления пробелов по краям, до 128 символов.

## Переменные окружения

| Переменная | Назначение / значение по умолчанию |
|---|---|
| `POSTGRES_DB`, `POSTGRES_USER`, `POSTGRES_PASSWORD` | Создание БД в Compose; задайте свои значения |
| `DATABASE_URL` | Подключение при запуске через Cargo; Compose формирует URL самостоятельно |
| `TELEGRAM_BOT_TOKEN` | Токен бота, через которого открывается Mini App |
| `JWT_SECRET` | Случайный секрет; код проверяет минимум 32 байта, случайность обеспечивает оператор |
| `JWT_ISSUER`, `JWT_AUDIENCE` | `smart-strength-accounts`, `smart-strength-api` |
| `ACCESS_TOKEN_TTL_SECONDS` | 900 секунд |
| `REFRESH_TOKEN_TTL_SECONDS` | 2592000 секунд (30 дней) |
| `TELEGRAM_AUTH_TTL_SECONDS` | 600 секунд |
| `TELEGRAM_FUTURE_SKEW_SECONDS` | Допустимое опережение часов Telegram: 30 секунд |
| `SERVER_HOST`, `SERVER_PORT` | `0.0.0.0:8081`; Compose фиксирует эти значения |
| `RUST_LOG` | `info,tower_http=info` |
| `CORS_ALLOWED_ORIGINS` | Адреса фронтенда через запятую; по умолчанию `http://localhost:5173` |
| `DATABASE_MAX_CONNECTIONS` | 10; текущий Compose использует значение по умолчанию |

Шаблон — [`.env.example`](../../.env.example). Бинарник не загружает `.env` автоматически: при запуске через Cargo экспортируйте переменные в окружение процесса. В production используйте хранилище секретов; не включайте токены в образ или Git.

## Запуск

Для контейнеров нужны Docker Engine/Desktop и Compose v2. Для Cargo — Rust 1.88 и доступная PostgreSQL. Команды из корня проекта:

```powershell
Copy-Item .env.example .env
notepad .env
docker compose --env-file .env -f infrastructure/compose.yaml up -d --build
docker compose --env-file .env -f infrastructure/compose.yaml ps
curl.exe http://localhost:8081/api/v1/health/live
curl.exe http://localhost:8081/api/v1/health/ready
```

API опубликован на `127.0.0.1:8081`, PostgreSQL наружу не опубликован. Для Cargo настройте отдельную локальную БД, экспортируйте `DATABASE_URL`, `TELEGRAM_BOT_TOKEN`, `JWT_SECRET` и выполните `cargo run -p accounts-service`. Значение `localhost:5432` из `.env.example` не даёт доступа к закрытой Compose-БД.

## Миграции и безопасность входа

Бинарник применяет встроенные SQLx-миграции перед открытием HTTP-порта. Текущий запуск рассчитан на одну реплику. Для нескольких реплик сначала организуйте отдельный контролируемый этап миграций; отдельной команды `migrate-only` сейчас нет.

Telegram-адаптер сортирует поля, строит data-check-string, выводит ключ через `HMAC_SHA256(key="WebAppData", data=bot_token)` и сравнивает HMAC в постоянном времени. Проверяются дубликаты, обязательные поля, JSON пользователя, TTL и будущая дата. Размер тела ограничен 16 КиБ. Отправлять нужно исходную строку `Telegram.WebApp.initData`; получение описано в [инструкции Postman](../../docs/postman-guide.md).

JWT использует фиксированный HS256 с проверкой `iss`, `aud`, `exp`, `sub`, `nbf`. При смене единственного `JWT_SECRET` ранее выданные access-токены перестанут проходить проверку; refresh-сессии сохраняются. Одновременная поддержка нескольких ключей пока не реализована.

## Проверки и CI

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo build --locked --release -p accounts-service
```

Модульные и HTTP-тесты используют подменённые зависимости. Тестовый verifier доступен в тестах, публичного обхода входа нет. PostgreSQL-тест по умолчанию пропускается; нужен отдельный тестовый сервер и пользователь с правом создания БД. На Linux:

```bash
DATABASE_URL=postgres://accounts_test:accounts_test@localhost:5432/accounts_test cargo test -p accounts-service --test postgres_integration -- --include-ignored
```

SQLx создаёт и удаляет изолированные тестовые БД. Не указывайте production-сервер. CI запускает PostgreSQL, Rust-проверки, интеграционный тест, сборку образа и проверку Compose с тестовыми переменными. Наличие workflow не означает, что он уже успешно выполнен.

## Эксплуатация и ограничения

HTTPS, обновления, backup/restore и откат описаны в [инструкции VPS](../../docs/vps-deployment.md). Откат приложения не отменяет применённую схему БД; для несовместимых изменений нужен отдельный план.

В MVP отсутствуют blacklist JWT, список устройств, друзья, ограничение частоты запросов и поддержка нескольких JWT-ключей. API тренировок описан как [предлагаемый контракт](../../contracts/workouts-profile.contract.md) и требует согласования с командой Workout Service.
