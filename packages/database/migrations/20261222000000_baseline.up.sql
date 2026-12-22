-- Every table belongs to an rsauth account. The composite foreign keys on (user_id, id) keep a
-- row of one owner from referring to a row of another.

CREATE TABLE accounts (
  created_at   timestamptz NOT NULL,
  updated_at   timestamptz NOT NULL,
  opening_date date        NOT NULL,
  closing_date date,
  id           uuid        PRIMARY KEY,
  user_id      uuid        NOT NULL REFERENCES auth.users (id) ON DELETE CASCADE,
  account_type text        NOT NULL CHECK (account_type IN (
                             'bank', 'credit_card', 'loan', 'stocks', 'bonds', 'mutual_funds',
                             'unknown', 'revenue', 'expense', 'tumbler')),
  bank         text        NOT NULL,
  variant      text,
  label        text        NOT NULL,
  -- Account number, statement passwords and matching rules, sealed with SECRET_KEY.
  secrets      bytea       NOT NULL,
  UNIQUE (user_id, id),
  CHECK (closing_date >= opening_date)
);

CREATE UNIQUE INDEX accounts_system_key ON accounts (user_id, account_type)
  WHERE account_type IN ('unknown', 'revenue', 'expense', 'tumbler');

CREATE TABLE categories (
  created_at timestamptz NOT NULL,
  updated_at timestamptz NOT NULL,
  id         uuid        PRIMARY KEY,
  user_id    uuid        NOT NULL REFERENCES auth.users (id) ON DELETE CASCADE,
  parent_id  uuid,
  name       text        NOT NULL,
  UNIQUE (user_id, id),
  FOREIGN KEY (user_id, parent_id) REFERENCES categories (user_id, id) ON DELETE CASCADE
);

CREATE UNIQUE INDEX categories_name_key ON categories (user_id, parent_id, lower(name))
  NULLS NOT DISTINCT;

CREATE TABLE tags (
  created_at timestamptz NOT NULL,
  updated_at timestamptz NOT NULL,
  id         uuid        PRIMARY KEY,
  user_id    uuid        NOT NULL REFERENCES auth.users (id) ON DELETE CASCADE,
  name       text        NOT NULL,
  UNIQUE (user_id, id)
);

CREATE UNIQUE INDEX tags_name_key ON tags (user_id, lower(name));

CREATE TABLE transaction_imports (
  created_at timestamptz NOT NULL,
  id         uuid        PRIMARY KEY,
  user_id    uuid        NOT NULL,
  account_id uuid        NOT NULL,
  UNIQUE (user_id, id),
  FOREIGN KEY (user_id, account_id) REFERENCES accounts (user_id, id) ON DELETE CASCADE
);

CREATE INDEX transaction_imports_account_idx ON transaction_imports (user_id, account_id);

CREATE TABLE transactions (
  created_at             timestamptz NOT NULL,
  updated_at             timestamptz NOT NULL,
  amount                 bigint      NOT NULL CHECK (amount > 0),
  date                   date        NOT NULL,
  id                     uuid        PRIMARY KEY,
  user_id                uuid        NOT NULL,
  source_account_id      uuid        NOT NULL,
  destination_account_id uuid        NOT NULL,
  category_id            uuid,
  subcategory_id         uuid,
  import_id              uuid,
  description            text        NOT NULL,
  ref_no                 text,
  UNIQUE (user_id, id),
  CHECK (source_account_id <> destination_account_id),
  CHECK (subcategory_id IS NULL OR category_id IS NOT NULL),
  FOREIGN KEY (user_id, source_account_id) REFERENCES accounts (user_id, id) ON DELETE CASCADE,
  FOREIGN KEY (user_id, destination_account_id) REFERENCES accounts (user_id, id)
    ON DELETE CASCADE,
  FOREIGN KEY (user_id, category_id) REFERENCES categories (user_id, id),
  FOREIGN KEY (user_id, subcategory_id) REFERENCES categories (user_id, id),
  FOREIGN KEY (user_id, import_id) REFERENCES transaction_imports (user_id, id) ON DELETE CASCADE
);

-- Balances are sums over these two, answered from the index alone.
CREATE INDEX transactions_source_idx ON transactions (user_id, source_account_id, date)
  INCLUDE (amount);
CREATE INDEX transactions_destination_idx ON transactions (user_id, destination_account_id, date)
  INCLUDE (amount);
CREATE INDEX transactions_date_idx ON transactions (user_id, date);
CREATE INDEX transactions_category_idx ON transactions (user_id, category_id)
  WHERE category_id IS NOT NULL;
CREATE INDEX transactions_subcategory_idx ON transactions (user_id, subcategory_id)
  WHERE subcategory_id IS NOT NULL;
CREATE INDEX transactions_import_idx ON transactions (user_id, import_id)
  WHERE import_id IS NOT NULL;

CREATE TABLE transaction_tags (
  user_id        uuid NOT NULL,
  transaction_id uuid NOT NULL,
  tag_id         uuid NOT NULL,
  PRIMARY KEY (transaction_id, tag_id),
  FOREIGN KEY (user_id, transaction_id) REFERENCES transactions (user_id, id) ON DELETE CASCADE,
  FOREIGN KEY (user_id, tag_id) REFERENCES tags (user_id, id) ON DELETE CASCADE
);

CREATE INDEX transaction_tags_tag_idx ON transaction_tags (user_id, tag_id);

CREATE TABLE rule_groups (
  created_at  timestamptz NOT NULL,
  updated_at  timestamptz NOT NULL,
  sort_order  integer     NOT NULL,
  id          uuid        PRIMARY KEY,
  user_id     uuid        NOT NULL REFERENCES auth.users (id) ON DELETE CASCADE,
  active      boolean     NOT NULL,
  title       text        NOT NULL,
  description text,
  UNIQUE (user_id, id)
);

CREATE TABLE rules (
  created_at      timestamptz NOT NULL,
  updated_at      timestamptz NOT NULL,
  sort_order      integer     NOT NULL,
  id              uuid        PRIMARY KEY,
  user_id         uuid        NOT NULL,
  group_id        uuid        NOT NULL,
  active          boolean     NOT NULL,
  stop_processing boolean     NOT NULL,
  run_on_create   boolean     NOT NULL,
  title           text        NOT NULL,
  description     text,
  condition       jsonb       NOT NULL,
  actions         jsonb       NOT NULL,
  FOREIGN KEY (user_id, group_id) REFERENCES rule_groups (user_id, id) ON DELETE CASCADE
);

CREATE INDEX rules_group_idx ON rules (user_id, group_id);

CREATE TABLE statements (
  created_at          timestamptz NOT NULL,
  opening_balance     bigint,
  closing_balance     bigint,
  period_start        date        NOT NULL,
  period_end          date        NOT NULL,
  id                  uuid        PRIMARY KEY,
  user_id             uuid        NOT NULL,
  account_id          uuid        NOT NULL,
  import_id           uuid,
  approximate         boolean     NOT NULL,
  transactions_synced boolean     NOT NULL,
  -- 2024-06, 2024 or FY24-2025.
  period              text        NOT NULL,
  UNIQUE (user_id, id),
  UNIQUE (user_id, account_id, period),
  CHECK (period_end >= period_start),
  FOREIGN KEY (user_id, account_id) REFERENCES accounts (user_id, id) ON DELETE CASCADE,
  FOREIGN KEY (user_id, import_id) REFERENCES transaction_imports (user_id, id)
    ON DELETE SET NULL (import_id)
);

CREATE INDEX statements_import_idx ON statements (user_id, import_id)
  WHERE import_id IS NOT NULL;

CREATE TABLE statement_files (
  size         bigint NOT NULL,
  user_id      uuid   NOT NULL,
  statement_id uuid   NOT NULL,
  format       text   NOT NULL CHECK (format IN ('pdf', 'csv', 'xlsx', 'xls', 'zip')),
  -- Sealed with SECRET_KEY.
  content      bytea  NOT NULL,
  PRIMARY KEY (statement_id, format),
  FOREIGN KEY (user_id, statement_id) REFERENCES statements (user_id, id) ON DELETE CASCADE
);

-- Sealed content does not compress.
ALTER TABLE statement_files ALTER COLUMN content SET STORAGE EXTERNAL;

-- Mailboxes with statements.
CREATE TABLE mail_sources (
  created_at timestamptz NOT NULL,
  updated_at timestamptz NOT NULL,
  id         uuid        PRIMARY KEY,
  user_id    uuid        NOT NULL REFERENCES auth.users (id) ON DELETE CASCADE,
  label      text        NOT NULL,
  -- Server, user name and password, sealed with SECRET_KEY.
  settings   bytea       NOT NULL
);

CREATE INDEX mail_sources_user_idx ON mail_sources (user_id);

CREATE TABLE sync_jobs (
  created_at  timestamptz NOT NULL,
  finished_at timestamptz,
  id          uuid        PRIMARY KEY,
  user_id     uuid        NOT NULL,
  account_id  uuid        NOT NULL,
  -- How often it was started: more than once when the server stopped meanwhile.
  attempts    integer     NOT NULL,
  status      text        NOT NULL
    CHECK (status IN ('queued', 'running', 'completed', 'failed', 'cancelled')),
  error       text,
  report      jsonb       NOT NULL,
  CHECK ((finished_at IS NULL) = (status IN ('queued', 'running'))),
  FOREIGN KEY (user_id, account_id) REFERENCES accounts (user_id, id) ON DELETE CASCADE
);

CREATE UNIQUE INDEX sync_jobs_active_key ON sync_jobs (user_id, account_id)
  WHERE status IN ('queued', 'running');
CREATE INDEX sync_jobs_account_idx ON sync_jobs (user_id, account_id, created_at DESC);

CREATE TABLE client_settings (
  updated_at timestamptz NOT NULL,
  user_id    uuid        PRIMARY KEY REFERENCES auth.users (id) ON DELETE CASCADE,
  settings   jsonb       NOT NULL
);

-- Accounts with end-to-end encryption (docs/adr/015-end-to-end-encryption.md). Their records are
-- in the two tables below and in none above.
CREATE TABLE sealed_accounts (
  -- Of the last change. It never goes back while the account is encrypted.
  version bigint NOT NULL,
  user_id uuid   PRIMARY KEY REFERENCES auth.users (id) ON DELETE CASCADE,
  phase   text   NOT NULL CHECK (phase IN ('sealing', 'sealed', 'opening', 'opened'))
);

CREATE TABLE sealed_records (
  updated_at timestamptz NOT NULL,
  version    bigint      NOT NULL,
  user_id    uuid        NOT NULL REFERENCES sealed_accounts (user_id) ON DELETE CASCADE,
  id         uuid        NOT NULL,
  kind       smallint    NOT NULL,
  -- Which key it is sealed with.
  kid        text        NOT NULL,
  sealed     bytea       NOT NULL,
  PRIMARY KEY (user_id, kind, id),
  UNIQUE (user_id, version)
);

CREATE TABLE sealed_files (
  updated_at timestamptz NOT NULL,
  user_id    uuid        NOT NULL REFERENCES sealed_accounts (user_id) ON DELETE CASCADE,
  id         uuid        NOT NULL,
  kid        text        NOT NULL,
  sealed     bytea       NOT NULL,
  PRIMARY KEY (user_id, id)
);

ALTER TABLE sealed_records ALTER COLUMN sealed SET STORAGE EXTERNAL;
ALTER TABLE sealed_files ALTER COLUMN sealed SET STORAGE EXTERNAL;
