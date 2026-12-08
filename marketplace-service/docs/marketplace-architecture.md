# Marketplace: данные, интеграция и принятые решения

## Владельцы данных

Accounts хранит идентичность, профиль, исходные персональные параметры и новый `creator_profiles`. Marketplace хранит размещённые автором видеокурсы и продажи. Workout Service продолжает владеть выполненными тренировками пользователя, программами и силовыми показателями. Видеокурс тренировки — контент, а не запись о выполнении упражнения.

Сервисы независимы: две PostgreSQL, разные пользователи БД, REST-интеграция без межбазовых FK. В marketplace `author_id`/`buyer_id` — UUID Accounts. Новая регистрация в marketplace не нужна. Любой активный аккаунт может создать курс; creator-profile необязателен. Публичный автор отображается через Accounts V2; telegramId не раскрывается этой публичной ручкой.

## Accounts V2

V1 не удалён. V2 предоставляет те же auth/refresh/logout, users/me GET/PATCH и training-profile GET/PUT, с теми же JSON-контрактами. Дополнения:

| Ручка | Назначение |
|---|---|
| GET `/api/v2/users/me/creator-profile` | `{userId,displayName,avatarUrl,creatorProfile}`; profile может быть null |
| PUT `/api/v2/users/me/creator-profile` | Полная замена `{headline,bio}`; лимиты 120/2000 символов |
| GET `/api/v2/users/{id}/creator` | Публичные имя/аватар/профиль автора, без telegramId |
| POST `/api/v2/internal/auth/introspect` | Bearer JWT + X-Service-Key; только между сервисами; проверяет активность аккаунта |

`creator_profiles.user_id` — PK/FK к users, ON DELETE CASCADE; headline VARCHAR(120), bio VARCHAR(2000), updated_at TIMESTAMPTZ. Оба текстовых поля NOT NULL, могут быть пустыми. Изменения проходят валидацию и SQL upsert. Слабый/отсутствующий ACCOUNTS_SERVICE_KEY выключает introspection ответом 503; V1 продолжает запускаться. Marketplace требует ключ >=32 байт. Заблокированный аккаунт не проходит introspection и больше не может обновить refresh-сессию.

## Marketplace DB

| Таблица | Поля и связи |
|---|---|
| courses | UUID id; UUID author_id из Accounts; title 120; description 6000; category; level; price_xtr INT 0..1000000; nullable cover_url; status draft/published/archived; created_at,updated_at |
| lessons | UUID id; FK course_id; title 160; position 1..1000, unique внутри курса; is_preview; nullable video_key UUID, duration_seconds INT, size_bytes BIGINT; created_at |
| orders | UUID id; buyer_id/author_id Accounts UUID; telegram_id только серверно; FK course_id; снимок title/amount_xtr/seller_amount_xtr; UUID idempotency_key; nullable invoice_link и checkout_query_id; status pending/paid/refunded; unique charge_id; created_at/expires_at/paid_at |
| payment_events | charge_id PK; FK order_id; kind paid/refunded; updated_at; хранит финальное состояние, а не полный payload с персональными данными |

Индексы: каталог по status/created_at; курсы автора; покупки по buyer/status; продажи по author/status; unique (buyer,idempotency_key); partial unique (buyer,course) для pending/paid. Деньги целочисленные XTR, вычисление комиссии через basis points без float. Удаление курса целиком API не предоставляет. Lesson DELETE только для draft.

## Переходы и транзакции

```text
курс: draft → published → archived
заказ: pending → paid → refunded
               ↘ refunded (ранний refund до задержанного success)
```

Для изменения черновика, уроков, завершения загрузки и публикации блокируется строка курса FOR UPDATE. Проверка готовности всех уроков и бесплатного превью выполняется в той же транзакции, что публикация. Опубликованный курс неизменяем; новая редакция создаётся новым курсом. Это исключает незаметную замену купленного материала.

Покупка фиксирует цену из БД, не из body клиента. Повторные checkout возвращают тот же незавершённый заказ. Pre-checkout атомарно закрепляет query ID. Событие оплаты и запись финального состояния платежа обновляются одной транзакцией с блокировкой заказа. Повтор одного charge не даёт повторного начисления; чужой Telegram ID/иная сумма/валюта отклоняются. Поздний success после refund ничего не восстанавливает.

## Медиа

Видео хранится в закрытом persistent volume под серверным UUID; имя файла от пользователя не используется. При загрузке идёт потоковая запись, лимит байтов и ffprobe до публикации метаданных. Платный URL не появляется в карточке курса. Playback выдаёт HS256-ticket на конкретный lesson UUID и viewer UUID на 300 секунд. GET проверяет ticket и entitlement заново, затем отдаёт Range через ServeFile. В `.env` отдельный PLAYBACK_SECRET; JWT_SECRET Accounts не передаётся marketplace.

При аварии между записью файла и фиксацией БД возможен orphan; нужен отдельный контролируемый сборщик мусора. Копирование подписанного URL и запись экрана не предотвращаются; DRM, HLS, CDN, resumable multipart, транскодирование, квоты, антивирус, watermark и модерация не реализованы.

## Платежи и выплаты

Digital goods в Mini App оплачиваются XTR. TelegramHttp вызывает createInvoiceLink и answerPreCheckoutQuery. API не вызывает setWebhook автоматически и не меняет существующую конфигурацию бота. Один общий webhook надо согласовать с разработчиком существующего бота.

Покупательский доступ выдаётся только по серверному successful_payment. Callback openInvoice не является подтверждением. RefundedPayment отзывает доступ и исключает продажу из начислений. Формального payout API и реальных переводов авторам нет; автор видит учтённые продажи/начисления, `payoutsAutomated=false`. Не называйте эту сумму балансом доступным к выводу. Неурегулированные pending-заказы и отменённые после pre-checkout оплаты требуют оператора; автоматическая сверка Telegram transactions пока не реализована.

Прочие ограничения MVP: нет корзины/подписок/отзывов/рейтинга/избранного; сортировка каталога только по новизне; q ищет подстроку в названии/описании; поддерживаются category,level,authorId,limit,offset. Есть фильтры и отдельная библиотека покупок, но отдельного агрегирующего BFF нет. При недоступном Accounts защищённые marketplace-запросы возвращают 503; публичный каталог продолжает работать.

Официальные источники: [Telegram Stars](https://core.telegram.org/bots/payments-stars), [createInvoiceLink](https://core.telegram.org/bots/api#createinvoicelink), [webhook](https://core.telegram.org/bots/api#setwebhook).
