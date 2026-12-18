# Smart Strength — микросервисы

- `Regservis/` — существующий Accounts Service, V1 сохранён, добавлен V2 для авторов и межсервисной проверки аккаунта.
- `marketplace-service/` — отдельный Rust/Axum-сервис курсов, загрузки видео, бесплатных превью, продажи за Telegram Stars и библиотеки покупателя.
- [Описание архитектуры и запуска](marketplace-service/README.md).
- [Дизайн экранов и используемые API](marketplace-service/docs/marketplace-frontend-design.md).
- [Сценарий Postman](marketplace-service/docs/marketplace-postman.md).
- [Модель данных, интеграция, платежи и ограничения](marketplace-service/docs/marketplace-architecture.md).
- [Accounts V2 OpenAPI](marketplace-service/contracts/accounts-v2.openapi.json), [Marketplace OpenAPI](marketplace-service/contracts/marketplace.openapi.json).
- [Деплой маркетплейса на существующий VPS](marketplace-service/docs/deploy-vps.md).
- [Что отправить фронтендеру](marketplace-service/FRONTEND.md).

Все файлы маркетплейса собраны в `marketplace-service/`: код, Compose, env-шаблоны, контракты, Postman, документация и архивы передачи. Исключение — GitHub Actions workflow в `.github/workflows/marketplace.yml`, поскольку GitHub запускает его только из корня репозитория. Доработки Accounts V2 остаются в своём сервисе `Regservis`.

Для локальной разработки из `marketplace-service` используйте `infrastructure/compose.dev.yaml` (поднимает также соседний Regservis). Для существующего VPS — `infrastructure/compose.yaml` (только маркетплейс, существующий Accounts не пересоздаёт). Инструкции находятся внутри папки маркетплейса.

## Демонстрация

Для запуска нужны Docker Compose и MP4-файл с видео H.264. Из каталога `marketplace-service` скопируйте `.env.example` в `.env`, задайте токен своего Telegram-бота, пароли БД и секреты, затем выполните:

```bash
docker compose --env-file .env -f infrastructure/compose.dev.yaml up --build -d
```

Accounts доступен на `http://localhost:8081`, Marketplace — на `http://localhost:8082`. Откройте обе проверки readiness в Postman, затем выполните [сценарий проверки API](marketplace-service/docs/marketplace-postman.md):

1. Войдите с актуальным `Telegram.WebApp.initData`. Ответ содержит `user.id`, access- и refresh-токены.
2. Сохраните профиль автора и создайте платный курс.
3. Добавьте два урока: бесплатный с `isPreview: true` и платный с `isPreview: false`.
4. Загрузите видео в каждый урок и опубликуйте курс.
5. Покажите курс в каталоге и воспроизведите бесплатный урок без авторизации.
6. Под другим аккаунтом проверьте, что платный урок до покупки возвращает HTTP 403. Автору собственный платный урок доступен без покупки.
7. Продемонстрируйте обновление токенов и завершение сессии.

Реальную покупку показывайте при настроенном Telegram webhook: доступ открывается после серверного подтверждения платежа. Локальный smoke-сценарий проверяет авторизацию, публикацию, загрузку и выдачу видео без реальных платежей:

```powershell
./tests/smoke-compose.ps1
```

Он требует PowerShell 7 и использует отдельный Compose-проект с портами `58081` и `58082`. Тестовые Telegram ID автора и покупателя — `1` и `2`. В обычном входе используется настоящий Telegram ID; внутренний UUID создаётся базой данных.

## Проверки перед показом

Из каждого каталога `Regservis` и `marketplace-service` выполните:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo build --locked --release
```

Для тестов с PostgreSQL отдельно задайте `DATABASE_URL` изолированного тестового сервера с правом создания БД и выполните `cargo test --all-targets -- --include-ignored`. Эти тесты по умолчанию пропускаются. Для скриптов развёртывания из корня репозитория выполните:

```bash
python3 -m unittest discover -s marketplace-service/tests -p test_deploy_tools.py -v
```

При показе Postman скрывайте токены, `initData` и серверные секреты.
