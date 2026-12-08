CREATE TABLE courses (
 id UUID PRIMARY KEY DEFAULT gen_random_uuid(), author_id UUID NOT NULL,
 title VARCHAR(120) NOT NULL CHECK(char_length(btrim(title))>0), description VARCHAR(6000) NOT NULL,
 category VARCHAR(32) NOT NULL CHECK(category IN ('strength','cardio','mobility','recovery')),
 level VARCHAR(24) NOT NULL CHECK(level IN ('beginner','intermediate','advanced')),
 price_xtr INT NOT NULL CHECK(price_xtr BETWEEN 0 AND 1000000), cover_url TEXT,
 status VARCHAR(16) NOT NULL DEFAULT 'draft' CHECK(status IN ('draft','published','archived')),
 created_at TIMESTAMPTZ NOT NULL DEFAULT now(), updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX courses_catalog ON courses(status,created_at DESC,id);
CREATE INDEX courses_author ON courses(author_id,created_at DESC);
CREATE TABLE lessons (
 id UUID PRIMARY KEY DEFAULT gen_random_uuid(), course_id UUID NOT NULL REFERENCES courses(id),
 title VARCHAR(160) NOT NULL CHECK(char_length(btrim(title))>0), position INT NOT NULL CHECK(position BETWEEN 1 AND 1000),
 is_preview BOOLEAN NOT NULL DEFAULT false, video_key UUID, duration_seconds INT CHECK(duration_seconds>0),
 size_bytes BIGINT CHECK(size_bytes>0), created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
 UNIQUE(course_id,position), CHECK((video_key IS NULL)=(duration_seconds IS NULL))
);
CREATE TABLE orders (
 id UUID PRIMARY KEY DEFAULT gen_random_uuid(), buyer_id UUID NOT NULL, telegram_id BIGINT NOT NULL CHECK(telegram_id>0),
 course_id UUID NOT NULL REFERENCES courses(id), author_id UUID NOT NULL, title VARCHAR(120) NOT NULL,
 amount_xtr INT NOT NULL CHECK(amount_xtr>0), seller_amount_xtr INT NOT NULL CHECK(seller_amount_xtr>=0 AND seller_amount_xtr<=amount_xtr),
 idempotency_key UUID NOT NULL, invoice_link TEXT, checkout_query_id TEXT, status VARCHAR(16) NOT NULL DEFAULT 'pending' CHECK(status IN ('pending','paid','refunded')),
 charge_id TEXT UNIQUE, created_at TIMESTAMPTZ NOT NULL DEFAULT now(), expires_at TIMESTAMPTZ NOT NULL DEFAULT now()+interval '30 minutes', paid_at TIMESTAMPTZ,
 UNIQUE(buyer_id,idempotency_key), CHECK(buyer_id<>author_id), CHECK((status='pending')=(charge_id IS NULL))
);
CREATE INDEX orders_library ON orders(buyer_id,status);
CREATE INDEX orders_sales ON orders(author_id,status,paid_at DESC);
CREATE UNIQUE INDEX one_active_purchase ON orders(buyer_id,course_id) WHERE status IN ('pending','paid');
CREATE TABLE payment_events (
 charge_id TEXT PRIMARY KEY, order_id UUID NOT NULL REFERENCES orders(id),
 kind VARCHAR(16) NOT NULL CHECK(kind IN ('paid','refunded')), updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
