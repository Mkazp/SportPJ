# Accounts Service: справочник API и сущностей

Машиночитаемый источник контракта — [`contracts/accounts.openapi.yaml`](../contracts/accounts.openapi.yaml). Архитектура и эксплуатация описаны в [`services/accounts-service/README.md`](../services/accounts-service/README.md).

## Маршруты

| Метод | Путь | Авторизация | Назначение |
|---|---|---|---|
| POST | `/api/v1/auth/telegram` | Telegram `initData` в теле | Проверка подписи, создание/поиск пользователя и сессии |
| POST | `/api/v1/auth/refresh` | Непрозрачный refresh-токен | Атомарная ротация пары токенов |
| POST | `/api/v1/auth/logout` | Bearer JWT + refresh token | Отзыв одной сессии |
| GET | `/api/v1/users/me` | Bearer JWT | Текущий аккаунт и флаг заполненности |
| PATCH | `/api/v1/users/me` | Bearer JWT | Изменение только `displayName` |
| GET | `/api/v1/users/me/training-profile` | Bearer JWT | Чтение исходных параметров; допускается null |
| PUT | `/api/v1/users/me/training-profile` | Bearer JWT | Полная замена исходных параметров |
| GET | `/api/v1/health/live` | Не требуется | Проверка работы процесса |
| GET | `/api/v1/health/ready` | Не требуется | Готовность с проверкой PostgreSQL |

JSON использует `camelCase`. Даты — строки ISO 8601 UTC, идентификаторы — строки UUID. Защищённые маршруты определяют пользователя только по проверенному JWT `sub`. Примеры запросов и ожидаемые коды — в [инструкции Postman](postman-guide.md).

## Сущности и связи

```text
users (1) ───── (1) training_profiles
  │                    PK/FK user_id, ON DELETE CASCADE
  │
  └────────── (N) auth_sessions
                       FK user_id, ON DELETE CASCADE
```

### `users`

| Поле | Тип | Правила |
|---|---|---|
| `id` | UUID | Первичный ключ, генерируется |
| `telegram_id` | BIGINT | Положительный, уникальный, неизменяемый через API |
| `username` | VARCHAR(64), null | Имя пользователя из проверенных данных Telegram |
| `display_name` | VARCHAR(128) | Непустое; единственное редактируемое поле аккаунта в API |
| `avatar_url` | TEXT, null | URL фото из проверенных данных Telegram |
| `status` | VARCHAR(16) | `active` или `blocked` |
| `created_at`, `updated_at` | TIMESTAMPTZ | Время создания и обновления в UTC |

### `training_profiles`

| Поле | Тип | Правила |
|---|---|---|
| `user_id` | UUID | Первичный и внешний ключ к `users` |
| `age` | SMALLINT, null | 14–100 |
| `sex` | VARCHAR(32), null | `male`, `female`, `other` |
| `height_cm` | SMALLINT, null | 100–250 |
| `weight_kg` | NUMERIC(5,2), null | 20–400 |
| `experience_level` | VARCHAR(32), null | `beginner`, `intermediate`, `advanced` |
| `goal` | VARCHAR(32), null | `build_muscle`, `gain_strength`, `lose_weight`, `general_fitness` |
| `workouts_per_week` | SMALLINT, null | 1–7 |
| `updated_at` | TIMESTAMPTZ | Время последней полной замены |

### `auth_sessions`

| Поле | Тип | Правила |
|---|---|---|
| `id` | UUID | Первичный ключ |
| `user_id` | UUID | Внешний ключ к `users`; индекс |
| `refresh_token_hash` | TEXT | Уникальный SHA-256-хеш из 64 символов; исходный токен не хранится |
| `expires_at` | TIMESTAMPTZ | Срок действия; позже времени создания |
| `revoked_at` | TIMESTAMPTZ, null | Устанавливается при выходе; null для неотозванной сессии |
| `created_at` | TIMESTAMPTZ | Время создания сессии |

Программы, упражнения, силовые показатели, история и настройки округления принадлежат Workout Service. Их предлагаемый контракт, требующий согласования, описан отдельно в [`contracts/workouts-profile.contract.md`](../contracts/workouts-profile.contract.md).
