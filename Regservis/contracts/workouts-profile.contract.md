# Smart Strength Workout Profile API — proposed contract

Status: **proposal, not implemented by Accounts Service**. The routes below belong to Workout Service and require agreement with its developer. An API Gateway/BFF may combine these results with Accounts data for the profile screen.

All routes use `Authorization: Bearer <accessToken>` and the authenticated `sub`; they must not accept another user's ID.

## Proposed routes

- `GET /api/v1/training/me/active-program` returns `{ "programId": "uuid", "durationWeeks": 9, "currentWeek": 1, "status": "active" }` or JSON `null` when no program is active.
- `GET /api/v1/training/me/strength-metrics` returns the Workout-owned strength metrics. Exact metric names, units, revision strategy, and empty-state response remain to be agreed.
- `PUT /api/v1/training/me/strength-metrics` replaces/updates metrics according to the future agreed schema.
- `GET /api/v1/training/me/weight-rounding` returns `{ "items": [{ "exerciseId": "uuid", "exerciseName": "Жим штанги лёжа", "roundingStepKg": 2.5 }] }`.
- `PUT /api/v1/training/me/weight-rounding` accepts `{ "items": [{ "exerciseId": "uuid", "roundingStepKg": 3.0 }] }` and returns `{ "success": true, "updatedCount": 1 }`.
- `GET /api/v1/training/me/history` returns the authenticated user's workout history; pagination and item schema remain to be agreed.

## Proposed rounding rules awaiting agreement

- The step belongs to a `(user, exercise)` pair.
- Design examples are 2.5 kg for bench press, 5 kg for leg press, and 1 kg for lateral raises.
- UI `+`/`−` changes the step by 0.5 kg; proposed allowed range is 0.5–20 kg.
- PUT atomically changes only listed exercises.
- Changing settings never rewrites completed workouts.
- Future recommendations round to the nearest step multiple, with exact halves rounded up.

Open questions: authorization issuer/audience compatibility, error envelope, strength-metric schema and units, history pagination, idempotency/versioning, and ownership of the exercise display name.
