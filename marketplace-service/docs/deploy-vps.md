# Деплой Marketplace на существующий сервер 2.27.46.152

Команды рассчитаны на ваш VPS Ubuntu с Docker, работающим Accounts в `/opt/smart-strength` и проектом Compose `smart-strength`. Маркетплейс ставится отдельно в `/opt/marketplace-service` и не переносит существующую БД. Настройки реального сервера в рамках упаковки не менялись.

Новая структура на компьютере:

```text
SportPJ/
  Regservis/                 # Accounts V2, V1 сохранён
  marketplace-service/       # всё для Marketplace
    src/ migrations/ tests/
    infrastructure/ scripts/
    contracts/ postman/ docs/
    handoff/                 # готовые архивы
```

## 1. Что загружать

В `marketplace-service/handoff` подготовлены:

- `marketplace-deploy.tar.gz` — новый микросервис, документация и инструменты деплоя.
- `accounts-v2-update.tar.gz` — обновление существующего сервиса аккаунтов, без .env и БД. Оно обязательно: старый Accounts не имеет introspection V2.
- `Smart-Strength-Marketplace-Frontend.zip` — только для фронтендера, на сервер он не нужен.

Готовые архивы можно сразу загружать. После изменений пересоберите их: в **PowerShell 7 на компьютере** перейдите в `C:\Users\admin\dsk\projects\SportPJ\marketplace-service` и выполните `./scripts/package-handoff.ps1`.

## 2. Проверка и резервная копия сервера

В **CMD на компьютере**:

```cmd
ssh root@2.27.46.152
```

Далее **на сервере** выполняйте команды по одной:

```bash
cd /opt/smart-strength
docker compose --env-file .env -f infrastructure/compose.yaml ps
curl -i http://127.0.0.1:8081/api/v1/health/ready
docker volume ls
docker network ls
```

Accounts DB должна быть healthy, readiness — 200. Среди сетей ожидается `smart-strength_accounts-access`. Если имена/каталог отличаются, не подставляйте выдуманные значения: используйте реальный проект и сеть обычного bridge, а не internal-сеть БД. Наши скрипты не удаляют volumes и не выполняют миграцию данных между базами.

Сделайте приватные копии перед обновлением:

```bash
install -d -m 700 /opt/smart-strength-backups
umask 077
cp -p .env /opt/smart-strength-backups/accounts-env-$(date -u +%Y%m%dT%H%M%SZ)
tar --exclude=target --exclude=.git --exclude=handoff --exclude=source.tar.gz -czf /opt/smart-strength-backups/accounts-source-$(date -u +%Y%m%dT%H%M%SZ).tar.gz -C /opt/smart-strength .
docker compose --env-file .env -f infrastructure/compose.yaml exec -T accounts-db sh -c 'pg_dump -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Fc' > /opt/smart-strength-backups/accounts-db-$(date -u +%Y%m%dT%H%M%SZ).dump
```

Убедитесь, что последняя команда закончилась без ошибки и dump имеет ненулевой размер (`ls -lh /opt/smart-strength-backups`). Бэкап содержит секреты/данные — не отправляйте его фронтендеру. Сохраните копию вне VPS.

## 3. Загрузка с компьютера

Откройте **новое CMD на компьютере**, сохранив SSH-окно:

```cmd
cd /d C:\Users\admin\dsk\projects\SportPJ\marketplace-service\handoff
scp marketplace-deploy.tar.gz accounts-v2-update.tar.gz root@2.27.46.152:/tmp/
```

Вернитесь в SSH-окно **сервера**:

```bash
mkdir -p /opt/marketplace-service
tar -xzf /tmp/marketplace-deploy.tar.gz -C /opt/marketplace-service
tar -xzf /tmp/accounts-v2-update.tar.gz -C /opt/smart-strength
```

Архивы не содержат production .env, поэтому его пароль БД и JWT_SECRET не перезаписываются. Исходники старой версии можно восстановить из source-backup; новая миграция creator_profiles добавляет таблицу, не удаляя существующие.

## 4. Автоматически заполните настройки без ручной вставки секретов

На сервере:

```bash
python3 /opt/marketplace-service/scripts/configure-vps.py --accounts-env /opt/smart-strength/.env --public-url https://2.27.46.152
```

Если python3 не установлен: `apt-get update`, затем `apt-get install -y python3`.

Скрипт:

- читает токен бота из текущего Accounts .env;
- создаёт новый пароль **отдельной Marketplace DB**, webhook-secret и playback-secret;
- добавляет общий ACCOUNTS_SERVICE_KEY в оба сервиса, сохраняя резервную копию изменённого Accounts .env;
- не меняет POSTGRES_PASSWORD и JWT_SECRET существующего Accounts;
- при повторном запуске сохраняет пароль и ключи Marketplace;
- прекращает работу при конфликтующих ключах/слабых существующих значениях, не заменяя их вслепую;
- не печатает секреты в терминал.

При другой Docker-сети добавьте `--accounts-network РЕАЛЬНОЕ_ИМЯ_СЕТИ`. PUBLIC_BASE_URL должен быть настоящим HTTPS origin без `/api/v1` и без завершающего пути. Для домена подставьте его вместо IP. CORS по умолчанию берётся из Accounts; для другого фронтенда при необходимости передайте `--cors https://АДРЕС_ФРОНТЕНДА` и согласованно разрешите этот origin в Accounts.

Не копируйте локальный .env на сервер. Не запускайте генерацию новых PostgreSQL-паролей поверх уже созданных БД.

## 5. Обновите только Accounts-приложение до V2

```bash
cd /opt/smart-strength
docker compose --env-file .env -f infrastructure/compose.yaml config --quiet
docker compose --env-file .env -f infrastructure/compose.yaml up -d --build --no-deps accounts-service
curl -i http://127.0.0.1:8081/api/v1/health/ready
docker network inspect smart-strength_accounts-access --format '{{.Name}}'
```

Повторите curl через несколько секунд, если приложение ещё применяет миграцию. Если readiness не 200, посмотрите `docker compose --env-file .env -f infrastructure/compose.yaml logs --tail=100 accounts-service` и не продолжайте запуск маркетплейса до устранения ошибки. Accounts DB не пересоздаётся; service key обновляется в окружении приложения при его пересоздании.

## 6. Запустите Marketplace

```bash
cd /opt/marketplace-service
docker compose --env-file .env -f infrastructure/compose.yaml config --quiet
docker compose --env-file .env -f infrastructure/compose.yaml up -d --build
docker compose --env-file .env -f infrastructure/compose.yaml ps
curl -i http://127.0.0.1:8082/api/v1/marketplace/health/ready
```

Ожидается HTTP 200 и `{"status":"ready","service":"marketplace-service"}`. При ошибке:

```bash
docker compose --env-file .env -f infrastructure/compose.yaml logs --tail=100 marketplace-service marketplace-db
```

Порт 8082 опубликован только на loopback. Внешний доступ будет через Nginx/HTTPS. PostgreSQL и каталог с видео не публикуются наружу.

## 7. Добавьте HTTPS-маршрут

Сначала проверьте, что уже работает старый HTTPS Accounts: `curl -i https://2.27.46.152/api/v1/health/ready`. Если сертификат отсутствует/истёк, используйте [инструкцию HTTPS по IP](https-ip.md). Не обходите ошибку сертификата через `-k` как постоянное решение.

Для конфигурации Nginx из предыдущих шагов чата (`/etc/nginx/conf.d/smart-strength-api.conf`, одна строка `listen 443 ssl;`):

```bash
python3 /opt/marketplace-service/scripts/install-nginx-route.py
```

Скрипт создаёт backup, добавляет include внутрь HTTPS server, выполняет nginx -t и reload. При ошибке возвращает предыдущие файлы. Существующие сертификаты и маршрут Accounts не заменяются. При сложной конфигурации скрипт откажется от автоматической правки: вручную включите `infrastructure/nginx-marketplace.location.conf` внутри правильного HTTPS server. В нём уже настроены upload до 1 GiB, таймауты и скрытие playback ticket из access log.

Проверьте **на компьютере в CMD без SSH-туннеля**:

```cmd
curl.exe -i https://2.27.46.152/api/v1/health/ready
curl.exe -i https://2.27.46.152/api/v1/marketplace/health/ready
curl.exe -i https://2.27.46.152/api/v1/marketplace/courses
```

Все три должны дать 200 (каталог может быть пустым). После этого URL не зависит от включённого компьютера. Чистая проверка 200 каталога не означает, что авторизация/оплата уже проверены: ниже нужен отдельный сценарий.

## 8. Подключите реальную оплату Telegram

Для чтения текущей настройки webhook, без изменения бота:

```bash
cd /opt/marketplace-service
python3 scripts/telegram-webhook.py
```

Если бот уже использует webhook на другом URL, не заменяйте его: согласуйте пересылку pre_checkout_query и payment-сообщений в Marketplace с разработчиком бота. Если бот использует getUpdates/polling, установка webhook отключит этот способ получения событий — это тоже нужно согласовать.

Только когда проверено, что другого обработчика бота нет или он согласованно заменяется именно этим endpoint, и публичный HTTPS уже работает:

```bash
python3 scripts/telegram-webhook.py --install-if-empty
```

Скрипт не напечатает bot token/webhook-secret и не затрёт другой URL. Pending updates не удаляются. Это отдельное внешнее изменение, а не часть сборки архивов. Если текущий webhook обслуживает другие функции бота, не вызывайте команду установки.

После настройки проверьте автора и покупателя разными аккаунтами: создание курса, два MP4, публикация, бесплатное превью, checkout, Telegram openInvoice, order.status=paid, библиотека/платный плеер. Без webhook каталог, авторский кабинет и бесплатные видео работают; выдача платного доступа после реальной оплаты не завершится. Выплаты авторам пока не автоматизированы.

## 9. Что отправить фронтендеру

Отправьте только `handoff/Smart-Strength-Marketplace-Frontend.zip`. После проверки публичных URL сообщите:

```text
accountsUrl = https://2.27.46.152
marketplaceUrl = https://2.27.46.152
Бот: @smart_strength_app_bot
```

Также укажите разрешённый origin фронтенда и готовность webhook. Внутри ZIP есть инструкция, Postman с Examples, OpenAPI и дизайн страниц. Два deploy-архива, .env, пароль root и серверные секреты фронтендеру не нужны.

## Перезапуск, резервные копии, откат

Marketplace имеет restart: unless-stopped. После изменения .env используйте `up -d --force-recreate marketplace-service`, а не простой restart. При обычном обновлении — backup Marketplace DB И media volume, затем up -d --build. Старый образ помечайте отдельным тегом до сборки новой версии. Откат приложения не отменяет применённую схему БД.

Не используйте `down -v`: это удаляет данные Marketplace. Не удаляйте существующие Accounts volumes. Nginx backup имеет суффикс `.backup-marketplace-*`; восстановить его можно копированием на место исходного файла с последующими nginx -t и reload. Accounts .env backup — отдельный приватный файл; возврат его ключа без синхронизации Marketplace временно нарушит межсервисную авторизацию.
