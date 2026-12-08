# Готовые архивы

Архивы уже собраны. Для их обновления используйте PowerShell 7 в папке marketplace-service:

```powershell
./scripts/package-handoff.ps1
```

- `marketplace-deploy.tar.gz` — код сервиса и вся его документация/конфигурация для `/opt/marketplace-service`, без локального .env, media, target и самих архивов.
- `accounts-v2-update.tar.gz` — обновлённый backend Accounts из соседней Regservis, для существующего `/opt/smart-strength`. Production .env и база данных в архив не входят.
- `Smart-Strength-Marketplace-Frontend.zip` — только Postman, API-контракты и описание экранов. Его и надо отправить фронтендеру.

Деплой описан в [пошаговой инструкции](../docs/deploy-vps.md). Подготовка архивов не выкладывает их на сервер и не изменяет настройки бота.
