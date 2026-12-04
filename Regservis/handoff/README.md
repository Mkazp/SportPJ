# Пакет Accounts API для передачи фронтенд-разработчице

Отправьте файл `Smart-Strength-Frontend-API.zip`. Внутри только явно выбранные документы контракта и Postman-файлы; .env и серверные секреты не включены.

После распаковки:

1. Прочитайте `docs/frontend-integration.md`.
2. Импортируйте `postman/Smart-Strength-Accounts.postman_collection.json` и `postman/Smart-Strength-Development.postman_environment.json` в Postman.
3. Выберите окружение Smart Strength Development. Examples можно изучать без сервера.
4. Для настоящих вызовов согласуйте HTTPS-домен API или отдельный SSH-доступ и установите baseUrl. Значение localhost:18081 работает только при туннеле на том же компьютере.
5. Для авторизации нужен свежий initData из Telegram Mini App нужного бота. Токен бота разработчице не требуется.

Архив собирается из текущих локальных файлов. Он не обновляет конфигурацию VPS и не настраивает публичный адрес автоматически. Подтверждена readiness по скриншоту владельца; сохранённые Examples являются иллюстрациями, а не результатами live-тестов всех операций.
