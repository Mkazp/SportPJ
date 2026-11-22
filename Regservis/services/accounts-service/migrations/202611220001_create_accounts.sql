CREATE TABLE users (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    telegram_id BIGINT NOT NULL UNIQUE CHECK (telegram_id > 0),
    username VARCHAR(64),
    display_name VARCHAR(128) NOT NULL CHECK (char_length(btrim(display_name)) > 0),
    avatar_url TEXT,
    status VARCHAR(16) NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'blocked')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE training_profiles (
    user_id UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    age SMALLINT CHECK (age BETWEEN 14 AND 100),
    sex VARCHAR(32) CHECK (sex IN ('male', 'female', 'other')),
    height_cm SMALLINT CHECK (height_cm BETWEEN 100 AND 250),
    weight_kg NUMERIC(5,2) CHECK (weight_kg BETWEEN 20 AND 400),
    experience_level VARCHAR(32) CHECK (experience_level IN ('beginner', 'intermediate', 'advanced')),
    goal VARCHAR(32) CHECK (goal IN ('build_muscle', 'gain_strength', 'lose_weight', 'general_fitness')),
    workouts_per_week SMALLINT CHECK (workouts_per_week BETWEEN 1 AND 7),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE auth_sessions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    refresh_token_hash TEXT NOT NULL UNIQUE CHECK (char_length(refresh_token_hash) = 64),
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (expires_at > created_at),
    CHECK (revoked_at IS NULL OR revoked_at >= created_at)
);

CREATE INDEX auth_sessions_user_id_idx ON auth_sessions(user_id);
CREATE INDEX auth_sessions_active_idx ON auth_sessions(user_id, expires_at) WHERE revoked_at IS NULL;

