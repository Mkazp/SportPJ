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

_-_
