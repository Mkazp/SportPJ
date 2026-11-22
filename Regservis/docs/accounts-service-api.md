# Accounts Service: API and entity reference

The machine-readable source of truth is [`contracts/accounts.openapi.yaml`](../contracts/accounts.openapi.yaml). Operational and architecture guidance is in [`services/accounts-service/README.md`](../services/accounts-service/README.md).

## Endpoints

| Method | Path | Authentication | Purpose |
|---|---|---|---|
| POST | `/api/v1/auth/telegram` | Telegram `initData` in body | Verify signature, create/find user, create session |
| POST | `/api/v1/auth/refresh` | Opaque refresh token | Atomically rotate session token pair |
| POST | `/api/v1/auth/logout` | Bearer JWT + refresh token | Revoke one session |
| GET | `/api/v1/users/me` | Bearer JWT | Read current account and completion flag |
| PATCH | `/api/v1/users/me` | Bearer JWT | Change only `displayName` |
| GET | `/api/v1/users/me/training-profile` | Bearer JWT | Read nullable initial parameters |
| PUT | `/api/v1/users/me/training-profile` | Bearer JWT | Fully replace nullable initial parameters |
| GET | `/api/v1/health/live` | None | Process liveness |
| GET | `/api/v1/health/ready` | None | PostgreSQL readiness |

All JSON DTOs use `camelCase`. Dates are UTC ISO 8601 strings, IDs are UUID strings, and protected endpoints derive the user exclusively from JWT `sub`.

## Entities and relationships

```text
users (1) ───── (1) training_profiles
  │                    PK/FK user_id, ON DELETE CASCADE
  │
  └────────── (N) auth_sessions
                       FK user_id, ON DELETE CASCADE
```

### `users`

| Field | Type | Rules |
|---|---|---|
| `id` | UUID | Primary key, generated |
| `telegram_id` | BIGINT | Positive, unique, immutable through API |
| `username` | VARCHAR(64), null | Verified Telegram username |
| `display_name` | VARCHAR(128) | Nonblank; only public editable account field |
| `avatar_url` | TEXT, null | Verified Telegram photo URL |
| `status` | VARCHAR(16) | `active` or `blocked` |
| `created_at`, `updated_at` | TIMESTAMPTZ | UTC lifecycle timestamps |

### `training_profiles`

| Field | Type | Rules |
|---|---|---|
| `user_id` | UUID | Primary key and FK to `users` |
| `age` | SMALLINT, null | 14–100 |
| `sex` | VARCHAR(32), null | `male`, `female`, `other` |
| `height_cm` | SMALLINT, null | 100–250 |
| `weight_kg` | NUMERIC(5,2), null | 20–400 |
| `experience_level` | VARCHAR(32), null | `beginner`, `intermediate`, `advanced` |
| `goal` | VARCHAR(32), null | `build_muscle`, `gain_strength`, `lose_weight`, `general_fitness` |
| `workouts_per_week` | SMALLINT, null | 1–7 |
| `updated_at` | TIMESTAMPTZ | Last full replacement |

### `auth_sessions`

| Field | Type | Rules |
|---|---|---|
| `id` | UUID | Primary key |
| `user_id` | UUID | FK to `users`; indexed |
| `refresh_token_hash` | TEXT | Unique 64-character SHA-256 digest; plaintext is never stored |
| `expires_at` | TIMESTAMPTZ | Must be after creation |
| `revoked_at` | TIMESTAMPTZ, null | Set on logout; null for non-revoked session |
| `created_at` | TIMESTAMPTZ | Session creation time |

Workout programs, exercises, strength metrics, workout history, and rounding settings are intentionally absent. Their unapproved proposed interface is documented separately in [`contracts/workouts-profile.contract.md`](../contracts/workouts-profile.contract.md).
