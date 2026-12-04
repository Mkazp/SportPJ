# Smart Strength — серверная часть

Accounts Service отвечает за вход через Telegram, аккаунты, сессии, профиль и исходные тренировочные параметры.

## Документация

- [Архитектура, настройка и запуск](services/accounts-service/README.md).
- [API, поля таблиц и связи](docs/accounts-service-api.md).
- [Импорт в Postman и проверка вызовов](docs/postman-guide.md).
- [Пакет API для разработчицы фронтенда](docs/frontend-integration.md).
- [Развёртывание на VPS с Ubuntu и HTTPS](docs/vps-deployment.md).
- [Спецификация OpenAPI](contracts/accounts.openapi.yaml).
- [Предлагаемый контракт Workout Service](contracts/workouts-profile.contract.md) — требует согласования.

## Быстрый локальный запуск

Запустите Docker Desktop с Linux containers. Из корня проекта в PowerShell:

```powershell
Copy-Item .env.example .env
notepad .env
# Замените POSTGRES_PASSWORD, TELEGRAM_BOT_TOKEN, JWT_SECRET.
docker compose --env-file .env -f infrastructure/compose.yaml up -d --build
curl.exe http://localhost:8081/api/v1/health/ready
```

Ожидается HTTP 200 и `{"status":"ready","service":"accounts-service"}`. Файл `.env` содержит секреты: храните его локально и не добавляйте в Git. Для входа нужен настоящий `Telegram.WebApp.initData` от Mini App вашего бота.

