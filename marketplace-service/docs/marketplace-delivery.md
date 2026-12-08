# Отчёт: Accounts V2 и Marketplace

## Реализовано

- Отдельный Rust/Axum/SQLx сервис в `marketplace-service`, соседний с `Regservis`.
- Личный кабинет любого активного автора: создание/изменение курса, добавление/редактирование/удаление draft-уроков, потоковая загрузка MP4, публикация и архив.
- Каталог с поиском/категорией/уровнем/автором и пагинацией, карточка с уроками и серверным canWatch.
- Обязательные бесплатные превью в платном курсе, полностью бесплатные курсы, защищённый просмотр платных уроков после покупки, Range/HEAD и короткие ссылки.
- Telegram Stars: invoice link, idempotency key, pre-checkout с атомарным query claim, подтверждение successful_payment, идемпотентность, возвраты и отзыв доступа, библиотека покупок, учёт продаж/комиссии автора.
- Accounts V2: совместимые auth/me/training-profile, публичный/личный профиль автора, серверная introspection. V1 сохранён. CORS исправлен для нескольких origins; refresh заблокированного аккаунта отклоняется.
- Две PostgreSQL, миграции, приватный volume видео, Dockerfile, общий Compose и CI. Работающая БД Accounts не мигрируется между сервисами.
- 20 Marketplace операций и 11 Accounts V2 операций в OpenAPI, 33 Postman-запроса с иллюстративными примерами, отдельный дизайн-документ экранов и API.

## Фактические проверки

Проверено локально 7 декабря 2026 года. Сервер VPS и настройки реального бота не менялись.

| Проверка | Результат |
|---|---|
| Cargo check Accounts/Marketplace | PASS |
| Cargo fmt --all -- --check | PASS |
| Cargo clippy --all-targets -- -D warnings, оба сервиса | PASS |
| Accounts cargo test --all-targets -- --include-ignored с отдельной PostgreSQL | PASS: 10 тестов, включая V1/V2, migration/creator-profile/concurrent login/session rotation |
| Marketplace cargo test --all-targets -- --include-ignored с отдельной PostgreSQL | PASS: 7 тестов, включая media policy/tickets/size cleanup/lifecycle/payments/Range/refund |
| Docker release build обоих образов | PASS: Linux Rust release binary, непривилегированный runtime |
| Общий docker compose config --quiet | PASS с dummy-env |
| Compose smoke: реальные Accounts V2 + Marketplace + две БД + MP4 | PASS: synthetic signed login под dummy bot token, introspection, creator profile, course/lessons, ffmpeg upload, ffprobe, publication, anonymous preview, Range 206, denied unpaid buyer |
| Redocly lint двух OpenAPI в одноразовом Linux Node-контейнере | PASS, только предупреждения о локальных server URL и отсутствии license metadata |
| Postman JSON/raw bodies/examples/JavaScript и пустые секреты окружения | PASS |
| Реальная покупка/возврат Stars через production Telegram | НЕ ВЫПОЛНЯЛАСЬ: требуют согласованного webhook/бота и реального тестового платежа |
| Автоматические выплаты авторам | НЕ РЕАЛИЗОВАНЫ: доступен только учёт начислений/продаж |

При проверке сборки была обнаружена и исправлена попытка создания существующего /media в Debian runtime. Windows Node/Redocly однажды завершился native-ошибкой после успешной валидации; финальная проверка выполнена в Linux-контейнере с exit code 0.

## Как запустить

Дополнение 8 декабря 2026 года: код, конфигурации, контракты, Postman и документы собраны в `marketplace-service`. Добавлены отдельный VPS Compose, скрипты подготовки настроек/маршрута Nginx и три архива передачи. Повторно прошли обе проверки Compose config, 7 Python-тестов инструментов деплоя, проверка архивов/пустых клиентских секретов/ссылок и Docker smoke после переноса файлов (реальный MP4, Accounts V2, Range 206, запрет платного просмотра без покупки). Rust-тесты и реальная оплата в рамках этой переупаковки повторно не запускались. Установка на существующий сервер описана в [отдельной инструкции](deploy-vps.md), содержимое комплекта фронтендера — в [FRONTEND.md](../FRONTEND.md).

Из SportPJ/marketplace-service скопируйте `.env.example` в `.env`, заполните секреты/пароли, затем `docker compose --env-file .env -f infrastructure/compose.dev.yaml up -d --build`. Для существующего Accounts-сервера сохраните старые credentials, JWT настройки и проверьте volume/project name до применения новой конфигурации. Это не команда автоматического обновления VPS.

Импортируйте два файла из `postman/` по инструкции `marketplace-postman.md`. Для live checkout нужен второй аккаунт Telegram и корректный webhook. Не запускайте весь Runner без учёта logout/archive/delete. Сначала проверьте preview/paid denial, затем реальную оплату и покупательскую библиотеку.

## Основные документы

- [Архитектура и БД](marketplace-architecture.md).
- [Дизайн экранов и ручки](marketplace-frontend-design.md).
- [Postman-сценарий](marketplace-postman.md).
- [Эксплуатация и ограничения](../README.md).
- [Marketplace OpenAPI](../contracts/marketplace.openapi.json).
- [Accounts V2 OpenAPI](../contracts/accounts-v2.openapi.json).

## Перед настоящими продажами

Настроить реальный HTTPS/public base URL, routing Nginx (включая большой upload и скрытие ticket в access log), единый webhook с существующей логикой бота, поддержку/возвраты, мониторинг и бэкапы обеих БД и media. Согласовать выплаты авторам. Добавить модерацию, квоты диска и rate limiting для публичного сервиса. Pending-заказы после expiry/отмены одобренного pre-checkout пока требуют сверки оператором. Транскодирование, HLS/CDN/DRM, resumable upload, рейтинги и прогресс просмотра не входят в этот MVP.
