# Установка Accounts Service на VPS

Инструкция рассчитана на отдельный VPS с Ubuntu 24.04 LTS, доступом SSH и sudo. Команды серверных разделов выполняются в Linux Bash. На существующем сервере учитывайте уже настроенные сайты, firewall и reverse proxy. Сам сервер в рамках подготовки документации не развёртывался.

## 1. Подготовьте сервер и Docker

Подключитесь с компьютера, заменив `deploy` и `VPS_IP` пользователем и адресом из панели провайдера:

```powershell
ssh deploy@VPS_IP
```

Установите Docker Engine и Compose plugin из официального репозитория Docker для Ubuntu:

```bash
sudo apt-get update
sudo apt-get install -y ca-certificates curl
sudo install -m 0755 -d /etc/apt/keyrings
sudo curl -fsSL https://download.docker.com/linux/ubuntu/gpg -o /etc/apt/keyrings/docker.asc
sudo chmod a+r /etc/apt/keyrings/docker.asc
```

Откройте `sudo nano /etc/apt/sources.list.d/docker.sources` и сохраните:

```text
Types: deb
URIs: https://download.docker.com/linux/ubuntu
Suites: noble
Components: stable
Signed-By: /etc/apt/keyrings/docker.asc
```

`noble` — Ubuntu 24.04; для другой ОС используйте соответствующую официальную инструкцию.

```bash
sudo apt-get update
sudo apt-get install -y docker-ce docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin openssl
sudo systemctl enable --now docker
sudo docker version
sudo docker compose version
```

Для первичной проверки достаточно SSH-порта. Для HTTPS далее разрешите входящие TCP 80 и 443 в firewall провайдера и ОС. Порты 8081 и 5432 наружу открывать не требуется. Не меняйте правила SSH без сохранения действующего доступа.

## 2. Перенесите проект

На сервере создайте каталог от имени вашего SSH-пользователя:

```bash
sudo mkdir -p /opt/smart-strength
sudo chown "$USER":"$(id -gn)" /opt/smart-strength
```

На Windows откройте PowerShell в текущем корне проекта — `C:\Users\admin\dsk\projects\SportPJ\Regservis` — и передайте исходники:

```powershell
tar.exe -czf "$env:TEMP\smart-strength-accounts.tar.gz" --exclude=target --exclude=.git --exclude=.env .
scp "$env:TEMP\smart-strength-accounts.tar.gz" deploy@VPS_IP:/opt/smart-strength/source.tar.gz
```

На сервере распакуйте архив и проверьте структуру:

```bash
cd /opt/smart-strength
tar -xzf source.tar.gz
ls Cargo.toml Cargo.lock services/accounts-service/Dockerfile infrastructure/compose.yaml
```

Передавайте именно корень с `Cargo.toml` и `Cargo.lock`: Dockerfile собирает workspace. Пароли и токены создаются на сервере, архив их не содержит.

## 3. Настройте окружение

```bash
cd /opt/smart-strength
cp .env.example .env
chmod 600 .env
openssl rand -hex 32
openssl rand -hex 32
nano .env
```

Два вывода используйте раздельно: первый как `POSTGRES_PASSWORD`, второй как `JWT_SECRET`. Удалите все значения-заглушки. Ключевые строки:

```dotenv
POSTGRES_DB=smart_strength_accounts
POSTGRES_USER=accounts_app
POSTGRES_PASSWORD=<первый случайный hex>
TELEGRAM_BOT_TOKEN=<настоящий токен вашего бота>
JWT_SECRET=<второй случайный hex>
CORS_ALLOWED_ORIGINS=https://app.example.com
```

Укажите настоящий адрес фронтенда Mini App в CORS, а не адрес Postman. Postman не требует разрешения CORS. Остальные TTL можно оставить из шаблона. Compose сам формирует `DATABASE_URL` с именем `accounts-db`; значение из `.env` применяется только при отдельном запуске Cargo. Hex-пароль удобен тем, что не требует URL-экранирования.

Не выполняйте `source .env`: Compose самостоятельно прочитает файл. Не отправляйте полный вывод `docker compose config` в чат — он может содержать секреты; для проверки используется `--quiet`. Изменение `POSTGRES_PASSWORD` после инициализации volume само по себе не меняет пароль пользователя PostgreSQL.

## 4. Соберите и запустите

Все команды — из `/opt/smart-strength`:

```bash
sudo docker compose --env-file .env -f infrastructure/compose.yaml config --quiet
sudo docker compose --env-file .env -f infrastructure/compose.yaml up -d --build
sudo docker compose --env-file .env -f infrastructure/compose.yaml ps
curl -i http://127.0.0.1:8081/api/v1/health/live
curl -i http://127.0.0.1:8081/api/v1/health/ready
```

Первая сборка скачивает образы и компилирует Rust; это может занять несколько минут. Процесс автоматически применяет миграции. Нужен ответ 200; readiness должен вернуть `{"status":"ready","service":"accounts-service"}`. При ошибке:

```bash
sudo docker compose --env-file .env -f infrastructure/compose.yaml logs --tail=100 accounts-service accounts-db
```

В Compose используется одна реплика, named volume с данными PostgreSQL и `restart: unless-stopped`. Не используйте `down -v` для обычного перезапуска: флаг `-v` удаляет volume с БД.

## 5. Проверьте с компьютера через SSH-туннель

Домен для этого шага не нужен. В отдельном PowerShell на компьютере:

```powershell
ssh -N -L 18081:127.0.0.1:8081 deploy@VPS_IP
```

Оставьте окно открытым. В Postman задайте `baseUrl=http://localhost:18081` и отправьте readiness. Команда `http://VPS_IP:8081` не сработает: API привязан к loopback сервера. Полный сценарий входа и профиля — в [инструкции Postman](postman-guide.md).

## 6. Настройте домен и HTTPS через Caddy

Для постоянного доступа создайте DNS A-запись `accounts.example.com` на IPv4 VPS. Указывайте AAAA только при рабочем IPv6. Замените пример своим доменом. Порты 80/443 должны быть доступны; существующий Nginx/Apache на этих портах нельзя запускать параллельно с Caddy без изменения схемы.

Установите Caddy из официального репозитория:

```bash
sudo apt-get install -y debian-keyring debian-archive-keyring apt-transport-https curl gnupg
curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/gpg.key' | sudo gpg --dearmor -o /usr/share/keyrings/caddy-stable-archive-keyring.gpg
curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/debian.deb.txt' | sudo tee /etc/apt/sources.list.d/caddy-stable.list
sudo chmod o+r /usr/share/keyrings/caddy-stable-archive-keyring.gpg /etc/apt/sources.list.d/caddy-stable.list
sudo apt-get update
sudo apt-get install -y caddy
sudo nano /etc/caddy/Caddyfile
```

На новом выделенном сервере сохраните конфигурацию ниже; при существующих сайтах добавьте отдельный блок, сохранив их настройки:

```caddyfile
accounts.example.com {
    reverse_proxy 127.0.0.1:8081
}
```

```bash
sudo caddy validate --config /etc/caddy/Caddyfile --adapter caddyfile
sudo systemctl enable --now caddy
sudo systemctl reload caddy
curl -i https://accounts.example.com/api/v1/health/ready
```

Caddy автоматически получает и продлевает сертификат при корректных DNS и доступности портов. В Postman поменяйте `baseUrl` на `https://accounts.example.com`. Отдельно разместите фронтенд Mini App и настройте его URL у бота: Accounts Service отдаёт API, без страницы интерфейса.

## 7. Обновления, backup и откат

До обновления создайте резервную копию:

```bash
cd /opt/smart-strength
mkdir -p backups
chmod 700 backups
umask 077
sudo docker compose --env-file .env -f infrastructure/compose.yaml exec -T accounts-db sh -c 'pg_dump -U "$POSTGRES_USER" -d "$POSTGRES_DB" -Fc' > "backups/accounts-$(date -u +%Y%m%dT%H%M%SZ).dump"
```

Проверьте успешный exit code и ненулевой размер. Храните копию вне VPS и регулярно проверяйте восстановление. Для тестового восстановления создайте отдельную БД; пример для одной копии (подставьте реальное имя файла):

```bash
sudo docker compose --env-file .env -f infrastructure/compose.yaml exec -T accounts-db sh -c 'createdb -U "$POSTGRES_USER" accounts_restore_check'
sudo docker compose --env-file .env -f infrastructure/compose.yaml exec -T accounts-db sh -c 'pg_restore --exit-on-error --no-owner -U "$POSTGRES_USER" -d accounts_restore_check' < backups/ИМЯ_КОПИИ.dump
```

Повторное создание существующей тестовой БД завершится ошибкой; для следующей проверки выбирайте новое имя. Не восстанавливайте поверх рабочей БД без отдельного плана.

Перед пересборкой сохраните ID текущего образа:

```bash
sudo docker inspect --format '{{.Image}}' "$(sudo docker compose --env-file .env -f infrastructure/compose.yaml ps -q accounts-service)"
```

Назначьте этому ID постоянный тег командой `sudo docker image tag ПОЛУЧЕННЫЙ_ID smart-strength-accounts:previous`. После переноса новых исходников:

```bash
sudo docker compose --env-file .env -f infrastructure/compose.yaml up -d --build accounts-service
curl -f https://accounts.example.com/api/v1/health/ready
```

Для отката создайте `/opt/smart-strength/infrastructure/rollback.yaml`:

```yaml
services:
  accounts-service:
    image: smart-strength-accounts:previous
```

```bash
sudo docker compose --env-file .env -f infrastructure/compose.yaml -f infrastructure/rollback.yaml up -d --no-build accounts-service
```

Откат образа не отменяет миграции. Предыдущая версия должна быть совместима с текущей схемой. Для возврата к обычному обновлению уберите rollback-файл из команды.

## 8. Диагностика

| Симптом | Что проверить |
|---|---|
| Docker daemon недоступен | `sudo systemctl status docker` |
| API постоянно перезапускается | Логи, переменные, длина JWT_SECRET, доступность БД |
| На сервере 200, с компьютера нет соединения | Используйте туннель или HTTPS, проверьте `baseUrl` |
| HTTPS не выпускается | DNS, 80/443, отсутствие конфликта proxy; `sudo journalctl -u caddy --no-pager -n 100` |
| Login возвращает 401 | Свежий initData, тот же бот, синхронизация часов `timedatectl status` |
| Сборка Rust завершилась с ошибкой/процесс убит | Полный build log и доступная RAM/диск; на малом VPS лучше собирать образ в CI |

Перед публичным запуском предусмотрите ограничение частоты запросов на шлюзе, мониторинг и резервное копирование. Наличие Dockerfile само по себе не обеспечивает эти функции.

Источники: [Docker для Ubuntu](https://docs.docker.com/engine/install/ubuntu/), [установка Caddy](https://caddyserver.com/docs/install), [reverse proxy Caddy](https://caddyserver.com/docs/quick-starts/reverse-proxy).
