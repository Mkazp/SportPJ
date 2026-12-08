# Marketplace Service — видеокурсы Smart Strength

Вся поставка находится в этой папке: `src`, `migrations`, `contracts`, `postman`, `docs`, `infrastructure`, `scripts`, `tests`, `handoff`. Для установки на ваш существующий сервер используйте [пошаговый деплой](docs/deploy-vps.md). Для передачи фронтендеру — [FRONTEND.md](FRONTEND.md) и готовый ZIP из `handoff`. Архивы пересобираются командой PowerShell 7 `./scripts/package-handoff.ps1`.

Каждый активный пользователь Accounts может стать автором: заполнить профиль, создать курс, загрузить уроки и продать доступ. Единица продажи MVP — курс целиком, не отдельный урок. Для платного курса обязательны минимум один бесплатный и один платный урок; все видео должны пройти проверку. Можно публиковать полностью бесплатные курсы с ценой 0.

## Структура

`domain.rs` содержит ограничения и политику доступа; `repository.rs` — SQLx, транзакции и модели БД; `ports.rs` — интерфейсы Accounts/Telegram и HTTP-адаптеры; `media.rs` — потоковая запись, ffprobe, подписанные ссылки; `payments.rs` — события оплаты/возврата; `http.rs` — REST DTO и маршруты; `migrations/` — отдельная схема PostgreSQL.

Marketplace не подключается к Accounts DB и не знает JWT_SECRET. На защищённый запрос он проверяет токен в Accounts V2 через introspection с общим ACCOUNTS_SERVICE_KEY. Пользователь выбирается из подтверждённого ответа, а не из клиентского authorId/buyerId. Доступные публичные карточки автора берутся фронтендом из Accounts V2.

## Локальный запуск Windows / Docker

Docker Desktop должен работать с Linux containers. Откройте CMD в папке `SportPJ/marketplace-service`:

```cmd
cd /d C:\Users\admin\dsk\projects\SportPJ\marketplace-service
copy .env.example .env
notepad .env
```

Если `.env` уже существует, не перезаписывайте его. Укажите рабочий токен бота и случайные секреты длиной от 32 байт: JWT_SECRET, ACCOUNTS_SERVICE_KEY, TELEGRAM_WEBHOOK_SECRET, PLAYBACK_SECRET. Для webhook используйте hex или символы A–Z/a–z/0–9/_/-. Пароли БД должны быть URL-safe (например, hex). Для генерации на Linux: `openssl rand -hex 32`, каждый секрет отдельно. Для разработки fee можно оставить 0; `PLATFORM_FEE_BPS=1000` означает 10%.

```cmd
docker compose --env-file .env -f infrastructure/compose.dev.yaml config --quiet
docker compose --env-file .env -f infrastructure/compose.dev.yaml up -d --build
curl.exe http://localhost:8081/api/v1/health/ready
curl.exe http://localhost:8082/api/v1/marketplace/health/ready
```

Для отдельного тестового проекта добавьте `-p sportpj-dev` во все команды Compose; это создаст отдельные volumes. Порты 8081/8082 должны быть свободны. Обе PostgreSQL закрыты, API публикуются только на loopback. Есть отдельные volumes для двух БД и приватных видео.

Миграции обоих сервисов запускаются при старте. В production запускайте одну реплику на этапе миграций; отдельной migrate-only команды пока нет. Не используйте `down -v` для обычного обновления.

## Загрузка и просмотр

Добавьте урок через JSON API, затем отправьте raw binary MP4 в `PUT /api/v1/marketplace/creator/lessons/{id}/video`, `Content-Type: video/mp4`. Это не multipart. Сервис потоково пишет файл в закрытый volume, ограничивает размер (по умолчанию 1 GiB), время загрузки 30 минут и проверяет ffprobe. Формат MVP: MP4/H.264 с необязательным AAC-аудио, до 6 часов. Транскодирования и HLS пока нет. Невалидный файл удаляется; файл становится доступен только после записи метаданных в БД.

На ошибке/отключении временный файл удаляется. После аварийного завершения процесса могут остаться `.part` или не привязанные к БД файлы; периодическую очистку надо организовать отдельно, сверяя ключи с БД. Ограничения общего диска/квот и антивирусная проверка не заменяются ограничением размера одного файла.

Плеер получает URL через `POST /lessons/{id}/playback`; ссылка действует 300 секунд и поддерживает GET/HEAD с HTTP Range. Платный урок доступен автору или покупателю с paid-заказом. Возврат перепроверяется при каждом новом GET видео, включая Range. Опубликованные уроки нельзя редактировать/удалять: это сохраняет содержимое оплаченных курсов. Архив убирает курс из каталога, но сохраняет доступ покупателям. Подписанный URL можно передать другому человеку в пределах TTL: это ограниченная bearer-ссылка, а не DRM.

## Оплата

Checkout принимает Idempotency-Key (UUID), создаёт pending-заказ со снимком цены/автора/комиссии и запрашивает Telegram createInvoiceLink. Приложение вызывает Telegram.WebApp.openInvoice. Сообщение фронтенда об успехе не открывает доступ: сервер ждёт successful_payment через проверенный webhook.

Webhook проверяет X-Telegram-Bot-Api-Secret-Token, payload заказа, Telegram ID покупателя, валюту XTR, сумму и charge ID. Pre-checkout атомарно закрепляется за одним query ID, чтобы два конкурентных подтверждения не одобрили одну покупку дважды. Повторные события идемпотентны; возврат не может быть отменён поздним повтором successful_payment. Доступ и начисление меняются транзакционно.

Pending-заказ живёт 30 минут. Повторный checkout возвращает прежний заказ; после истечения или отмены уже одобренного pre-checkout требуется сверка оператором. Автоматическая отмена/разблокировка таких заказов не реализована, чтобы не создавать новые счета поверх невыясненного платежа.

Деньги поступают на бота платформы. `sellerAccruedXtr` — учёт начислений с учётом комиссии/возвратов, не доступный к автоматическому выводу баланс. Выплаты авторам и юридические условия продаж необходимо организовать отдельно. Продажа/выплата — разные процессы, Telegram API не делает автоматический split между произвольными авторами.

## VPS и HTTPS

Для существующего Accounts на VPS предпочтительна [новая инструкция](docs/deploy-vps.md): она запускает Marketplace отдельным проектом через `infrastructure/compose.yaml`, не переносит Accounts DB и не требует общего env с JWT_SECRET. Описание общего dev-стека ниже относится только к варианту совместного развёртывания.

На существующем VPS сначала сделайте backup Accounts DB и сохраните текущий `.env`. При переходе на общий Compose перенесите в корневой `.env` прежние POSTGRES_DB/USER/PASSWORD и JWT_SECRET без изменения. Имя проекта `smart-strength` и ключ volume `accounts-db-data` сохранены, но перед применением проверьте реальное имя существующего volume через `docker volume ls`. Смена project name создаст другую БД вместо использования старой. Новый marketplace использует свою БД и свой пароль.

Для совместного dev-стека нужны две соседние папки `Regservis` и `marketplace-service`; общий Compose теперь находится в `marketplace-service/infrastructure/compose.dev.yaml`. Не копируйте локальный `.env` поверх production. Старый образ Accounts без V2 не подойдёт для маркетплейса.

На одном HTTPS-адресе API направляйте в Nginx `/api/v1/marketplace/` на `127.0.0.1:8082`, а `/api/v1/` и `/api/v2/` — на `127.0.0.1:8081`. Для marketplace location добавьте `client_max_body_size 1024m`, `proxy_request_buffering off`, `proxy_read_timeout 1800s`, `proxy_send_timeout 1800s` (при увеличении MAX_UPLOAD_BYTES согласуйте лимит Nginx). Не включайте `$args`/`$request_uri` в access log для видео: query содержит ticket. Используйте лог-формат с `$uri`. Не создавайте публичный alias/static route на volume с видео.

`PUBLIC_BASE_URL` должен быть настоящим HTTPS-адресом API; иначе плеер получит localhost. `CORS_ALLOWED_ORIGINS` задаёт адреса фронтенда, не API. В V2 исправлена поддержка нескольких origins; диапазон Range и Idempotency-Key разрешены CORS.

Webhook на боте один. Не вызывайте setWebhook автоматически и не затирайте существующий обработчик бота: сначала согласуйте маршрутизацию. Нужен URL `https://ВАШ_API/api/v1/marketplace/telegram/webhook`, secret_token из TELEGRAM_WEBHOOK_SECRET и allowed_updates с message/pre_checkout_query. Если обработчик уже существует, он должен безопасно передавать эти события маркетплейсу. Инструкции: [Telegram payments](https://core.telegram.org/bots/payments-stars), [setWebhook](https://core.telegram.org/bots/api#setwebhook).

Перед запуском реальных продаж обеспечьте поддержку покупателя (`/paysupport`, правила/возвраты), обработку спорных/зависших оплат, мониторинг webhook, копии обеих БД И media volume, проверку прав на контент, модерацию и квоты. Автоматическое удаление автором опубликованного оплаченного контента не допускается.

## Проверки

Из папки сервиса:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo build --locked --release
```

Для integration tests нужен отдельный PostgreSQL-сервер с правом CREATE DATABASE; SQLx создаёт свои тестовые БД. Никогда не используйте production URL. На Windows PowerShell, для заранее поднятой изолированной тестовой PostgreSQL:

```powershell
$env:DATABASE_URL='postgres://sportpj_test:isolated_test_only@127.0.0.1:55439/sportpj_test'
cargo test --test lifecycle -- --include-ignored
```

В CI эти тесты запускаются с отдельным PostgreSQL service. Mock Telegram находится только в tests; публичного simulate-payment/bypass-auth endpoint нет. Реальную оплату Stars нельзя считать проверенной по результату mock-тестов.

Полные справочники: [архитектура/БД](docs/marketplace-architecture.md), [экраны фронтенда](docs/marketplace-frontend-design.md), [Postman](docs/marketplace-postman.md), [OpenAPI](contracts/marketplace.openapi.json).

Для воспроизводимого smoke-теста без реального бота/денег запустите в PowerShell `./tests/smoke-compose.ps1` из папки marketplace-service. Скрипт использует только sample dummy-env, отдельный Compose-проект `sportpj-marketplace-e2e` и синтетические подписи под dummy bot token, генерирует настоящий MP4 через ffmpeg в контейнере и проверяет Accounts V2, межсервисную проверку, upload/ffprobe/preview/Range. Порты 58081/58082 должны быть свободны; обычный локальный Accounts на 8081 не затрагивается. Для override-файла нужен Compose >=2.24.4. Это не production bypass endpoint и не проверка фактического списания Stars.
