# Smart Strength backend

This repository currently contains the [Accounts Service](services/accounts-service/README.md), its [API/entity reference](docs/accounts-service-api.md), [OpenAPI contract](contracts/accounts.openapi.yaml), and the separate [proposed Workout profile contract](contracts/workouts-profile.contract.md).

Quick start: copy `.env.example` to `.env`, replace all placeholder secrets, then run `docker compose --env-file .env -f infrastructure/compose.yaml up --build`.

