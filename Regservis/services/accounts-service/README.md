# Smart Strength Accounts Service

Rust/Axum REST service that owns Telegram identity, automatic account creation, server-side refresh sessions, the user-facing account profile, and initial personal/training parameters. It deliberately does **not** own programs, exercises, strength results, workout history, or weight-rounding rules; those are Workout Service data described only in `contracts/workouts-profile.contract.md`.

## Architecture and data ownership

The service uses a lightweight ports-and-adapters structure:

- `domain` contains users, training profiles, enums, invariants, and typed errors without Axum or SQLx.
- `application/AuthService` coordinates verified Telegram identity, idempotent registration, token issuance, refresh rotation, and logout.
- `application/ProfileFacade` coordinates user and training-profile reads so `trainingProfileCompleted` is computed consistently, and validates writes before persistence.
- `ports` defines repository, Telegram verifier, and access-token interfaces. Constructor injection lets tests replace all three.
- `adapters/telegram/TelegramAuthAdapter` is the Adapter pattern: it validates Telegram's external format and maps only verified fields into the domain model.
- `adapters/postgres/PostgresAccountRepository` is the Repository pattern and contains parameterized SQL; HTTP handlers contain no SQL.
- `adapters/http` maps REST DTOs, bearer authentication, and errors to the application layer.

The registration transaction uses `INSERT ... ON CONFLICT DO NOTHING` followed by a new-statement read inside the transaction. PostgreSQL's unique `telegram_id` constraint serializes concurrent first logins, and the second statement observes the winning row. A blank `training_profiles` row is created with each new user, so GET always has a stable object with nullable values.

Refresh tokens are 256 random bits, returned once, and stored only as SHA-256 digests. SHA-256 is suitable here because the source is high-entropy random data rather than a password. Rotation is one conditional `UPDATE ... RETURNING`, making two concurrent uses mutually exclusive. Logout revokes only the supplied session. Already issued JWTs remain valid until their short `exp`; there is no JWT blacklist in this MVP.

## Database schema

`users` has UUID `id`, unique positive `telegram_id`, optional Telegram username/avatar, editable nonblank `display_name`, `active|blocked` status, and UTC timestamps. `training_profiles.user_id` is a one-to-one FK with cascade deletion; every training input is nullable and constrained in SQL. `auth_sessions` is many-to-one to users, stores a unique 64-character refresh digest, expiry/revocation, and is indexed by user plus active expiry. See `migrations/202611220001_create_accounts.sql` for the authoritative constraints.

The profile is complete only when all seven fields are non-null: age, sex, height, weight, experience, goal, and workouts per week. PUT is full replacement: omitted or JSON `null` fields become SQL NULL. Ranges are age 14–100, height 100–250 cm, weight 20–400 kg, and workouts 1–7. Enums are identical in Rust, SQL, and OpenAPI.

## Configuration

Rust 1.88+, PostgreSQL 17 (or a compatible supported version), and a real Telegram bot token are required. Copy the root `.env.example`; never commit `.env`.

Important variables are `DATABASE_URL`, `TELEGRAM_BOT_TOKEN`, `JWT_SECRET` (at least 32 random bytes), `JWT_ISSUER`, `JWT_AUDIENCE`, token TTLs, Telegram initData TTL/skew, bind address, CORS origins, log filter, and pool size. Production secrets should come from the orchestrator's secret manager, not an image, Compose file, shell history, or source control. Rotate an HMAC JWT secret by deploying a planned multi-key verification window or accepting that old access tokens become invalid; this MVP accepts one active key.

## Local run

With Docker from the repository root:

```bash
cp .env.example .env
# replace POSTGRES_PASSWORD, TELEGRAM_BOT_TOKEN and JWT_SECRET
docker compose --env-file .env -f infrastructure/compose.yaml up --build
curl http://localhost:8081/api/v1/health/live
curl http://localhost:8081/api/v1/health/ready
```

PostgreSQL is internal-only; only `127.0.0.1:8081` is published. With a separately running database:

```bash
cargo run -p accounts-service
```

The binary runs embedded SQLx migrations before accepting traffic. That is convenient for one local instance. In multi-replica production, run the same migration set once as a controlled release job before scaling the application; do not let uncontrolled replicas race migrations.

## Telegram login

The frontend must send the exact raw `window.Telegram.WebApp.initData` string to `POST /api/v1/auth/telegram`. Never send `initDataUnsafe`, a client-supplied Telegram ID, a parsed/re-encoded query, or log the payload. Obtain current initData by opening the real Mini App through the configured bot; it expires after 600 seconds by default. There is no production bypass endpoint.

```bash
curl -X POST http://localhost:8081/api/v1/auth/telegram \
  -H 'Content-Type: application/json' \
  --data '{"initData":"<fresh exact Telegram.WebApp.initData>"}'
```

The adapter applies Telegram's Mini Apps HMAC-SHA-256 algorithm: sorted data-check fields, `HMAC_SHA256(key="WebAppData", data=bot_token)` as the secret key, and constant-time MAC verification. It rejects missing/duplicate fields, malformed user JSON, stale/future auth dates, and payloads over 16 KiB. Tokens and initData are never intentionally logged.

## API and Postman

The canonical API is `contracts/accounts.openapi.yaml`. Import `postman/Smart-Strength-Accounts.postman_collection.json` and `postman/Smart-Strength-Local.postman_environment.json`, select the environment, paste a fresh exact initData only into the login request body, and run Authentication first. Scripts save returned access/refresh tokens and assert key fields. PATCH `/users/me` accepts only `displayName`; unknown/protected fields are rejected. All protected routes derive identity only from verified JWT `sub`.

## Checks and tests

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo build --release -p accounts-service
```

Unit tests use in-memory ports and a test-only Telegram signature helper—there is no HTTP test bypass. The ignored `sqlx::test` requires an isolated PostgreSQL admin URL and creates/drops its own test database:

```bash
DATABASE_URL=postgres://accounts_test:accounts_test@localhost:5432/accounts_test cargo test -p accounts-service --test postgres_integration -- --include-ignored
```

Never point it at production. CI starts an isolated PostgreSQL service, runs unit and included integration tests, validates formatting/clippy/release, builds the image, and validates Compose with dummy non-production values. Pull requests receive no production secrets.

## Deployment and operations

Terminate public HTTPS at a maintained reverse proxy/load balancer and keep the service/database networks private. Set exact Mini App origins in CORS. Use immutable image tags, health probes, resource limits, log collection without request secrets, and a controlled migration job. Docker alone is not a secure deployment.

Before upgrade, run and verify a PostgreSQL backup such as `pg_dump -Fc`; periodically test restore into an isolated database with `pg_restore`. Roll back the application by redeploying the previous immutable image. Applied database migrations are forward-only and are **not** automatically rolled back; incompatible schema changes need an explicit expand/migrate/contract plan.

## Assumptions and known limits

- HS256 is fixed and validation pins algorithm, issuer, audience, expiry, subject, and not-before. A managed asymmetric key set is a future scaling option.
- Display name is initialized from Telegram once and thereafter user-editable; repeat Telegram logins refresh username/avatar without overwriting the chosen display name.
- Sessions are per login/device. Logout does not revoke other sessions or already-issued access tokens.
- Rate limiting, distributed abuse controls, key rotation with multiple active keys, session inventory, and friends are outside this MVP and should be added at gateway/service level before a public launch.
- Workout endpoints are proposals only. Exercise identity/display ownership, strength units, history pagination, error compatibility, and rounding semantics still require agreement with the Workout team.
