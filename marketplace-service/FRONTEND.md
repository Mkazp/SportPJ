# Что передать фронтенд-разработчику

Отправьте **один файл** `handoff/Smart-Strength-Marketplace-Frontend.zip`. Архив содержит эту инструкцию, Postman-коллекцию/пустое окружение, два OpenAPI и дизайн экранов. Исходники backend, .env, пароли БД, JWT_SECRET, bot token и ключи webhook туда не входят.

После распаковки разработчик должен:

1. Прочитать [описание экранов и вызовов](docs/marketplace-frontend-design.md).
2. Импортировать [коллекцию](postman/Smart-Strength-Marketplace.postman_collection.json) и [окружение](postman/Smart-Strength-Marketplace-Local.postman_environment.json) через Postman → Import.
3. Выбрать окружение Smart Strength Marketplace Local и указать настоящий URL после проверки деплоя:

   ```text
   accountsUrl = https://2.27.46.152
   marketplaceUrl = https://2.27.46.152
   ```

   Это планируемый адрес вашего сервера, а не утверждение, что новая версия уже на нём установлена. Порт 8082 и SSH-доступ фронтендеру не нужны при настроенном HTTPS reverse proxy. Локальные значения 8081/8082 в шаблоне надо заменить.

4. Проверить GET `/api/v1/health/ready` (Accounts) и GET `/api/v1/marketplace/health/ready` (Marketplace).
5. Открыть Mini App через `@smart_strength_app_bot`, взять исходный `window.Telegram.WebApp.initData` и выполнить POST `/api/v2/auth/telegram`. Одни access/refresh-токены используются для обоих сервисов. Сам bot token не нужен фронтенду.
6. Выполнить [ручной сценарий](docs/marketplace-postman.md): автор создаёт курс и два урока, загружает MP4; второй аккаунт покупает курс через Stars; доступ открывается после серверного webhook. Бесплатный урок можно смотреть без покупки.

Основные контракты: [Marketplace](contracts/marketplace.openapi.json), [Accounts V2](contracts/accounts-v2.openapi.json). Дизайн описывает каталог, карточку курса, плеер, оплату, библиотеку и кабинет автора с привязкой к ручкам. Примеры ответов в Postman иллюстративные, не рабочие токены и не подтверждённые продажи.

Отдельно сообщите разработчику: URL фронтенда, который разрешён CORS, имя бота, готов ли webhook оплаты. Единица продажи — курс целиком; автоматические выплаты авторам пока не реализованы. До настройки webhook можно делать каталог, авторский кабинет, загрузку и бесплатный плеер; реальную выдачу доступа после покупки нужно проверить отдельно.

Не пересылайте разработчику заполненный .env или окружение Postman с токенами. Получение секретов сервера не требуется для интеграции клиента.
