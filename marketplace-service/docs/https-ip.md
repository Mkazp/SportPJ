# Если HTTPS по IP ещё не настроен

Покупать домен для этого варианта не нужно. Нужен постоянный публичный IP VPS, свободные/доступные TCP 80/443 и доверенный сертификат на IP. Команды ниже предназначены для нового HTTPS server, когда существующего рабочего конфига ещё нет. Если HTTPS уже настроен, используйте его, а не заменяйте конфигурацию этим шаблоном.

На сервере Ubuntu от root:

```bash
apt-get update
apt-get install -y nginx snapd
systemctl enable --now nginx
systemctl enable --now snapd.socket
snap install --classic certbot
/snap/bin/certbot --version
```

Если Certbot snap уже установлен, вместо install используйте `snap refresh certbot`. Для webroot IP-сертификатов требуется Certbot >=5.4. Разрешите входящие TCP 80/443 в панели провайдера и, если UFW активен, командами `ufw allow 80/tcp` и `ufw allow 443/tcp`. SSH-порт не закрывайте.

С компьютера проверьте `curl.exe -I http://2.27.46.152` — Nginx должен отвечать. Если соединения нет, сначала исправьте firewall. Далее на сервере:

```bash
/snap/bin/certbot certonly --webroot -w /var/www/html --ip-address 2.27.46.152 --preferred-profile shortlived --cert-name smart-strength-ip --agree-tos
```

Укажите email, если будет запрос. После успешного выпуска файлы должны находиться в `/etc/letsencrypt/live/smart-strength-ip/`. Не продолжайте при ошибке выпуска. Только если `/etc/nginx/conf.d/smart-strength-api.conf` ещё отсутствует:

```bash
test ! -e /etc/nginx/conf.d/smart-strength-api.conf && cp /opt/marketplace-service/infrastructure/nginx-ip.conf.example /etc/nginx/conf.d/smart-strength-api.conf
nginx -t
systemctl reload nginx
```

Если файл уже существует, не перезаписывайте его: проверьте существующие пути сертификатов/серверные блоки. После nginx -t с ошибкой reload не выполняйте. Для другого IP/имени сертификата шаблон надо изменить согласованно.

Настройте reload после продления сертификата:

```bash
mkdir -p /etc/letsencrypt/renewal-hooks/deploy
printf '%s\n' '#!/bin/sh' 'set -e' '/usr/sbin/nginx -t' '/bin/systemctl reload nginx' > /etc/letsencrypt/renewal-hooks/deploy/reload-nginx
chmod 755 /etc/letsencrypt/renewal-hooks/deploy/reload-nginx
systemctl list-timers --all | grep certbot
/snap/bin/certbot renew --dry-run
```

Certbot snap должен иметь активный таймер. IP-сертификат короткоживущий, около шести дней: без автоматического продления доступ снова перестанет работать. При уже истёкшем сертификате после исправления challenge-доступа выполните `/snap/bin/certbot renew`, затем `nginx -t` и `systemctl reload nginx`.

С компьютера без туннеля проверьте `curl.exe -i https://2.27.46.152/api/v1/health/ready`, без `-k`. Затем вернитесь к [деплою Marketplace](deploy-vps.md), шаг 7: `python3 /opt/marketplace-service/scripts/install-nginx-route.py` добавит отдельный маршрут нового сервиса.

Источник алгоритма выпуска/продления: [Let’s Encrypt — IP certificates in Certbot](https://letsencrypt.org/2026/03/11/shorter-certs-certbot).
