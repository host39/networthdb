-- The copy of an encrypted account on this device. SQLCipher encrypts the whole file.

-- Every record there is or was. `no` stands for its id in all other tables.
CREATE TABLE records (
  no      INTEGER PRIMARY KEY,
  kind    INTEGER NOT NULL,
  id      BLOB    NOT NULL,
  -- The server's version of the record that this one was made from, 0 for none.
  version INTEGER NOT NULL,
  -- Counts the changes. A lower one than held is an old copy.
  rev     INTEGER NOT NULL,
  -- Which of `keys` sealed what the server has.
  key     INTEGER NOT NULL,
  live    INTEGER NOT NULL,
  -- 0 as on the server, 1 sealed there with another key, 2 changed here.
  dirty   INTEGER NOT NULL,
  -- The record as JSON. A transaction has its own table instead.
  value   TEXT,
  UNIQUE (kind, id)
);

CREATE INDEX records_dirty ON records (no) WHERE dirty > 0;

CREATE TABLE keys (no INTEGER PRIMARY KEY, kid TEXT NOT NULL UNIQUE);

-- Where the sync stands.
CREATE TABLE meta (name TEXT PRIMARY KEY, value NOT NULL) WITHOUT ROWID;

CREATE TABLE transactions (
  no          INTEGER PRIMARY KEY,
  -- 20240601
  date        INTEGER NOT NULL,
  amount      INTEGER NOT NULL,
  source      INTEGER NOT NULL,
  destination INTEGER NOT NULL,
  category    INTEGER,
  subcategory INTEGER,
  import      INTEGER,
  -- Microseconds since 1970.
  created     INTEGER NOT NULL,
  updated     INTEGER NOT NULL,
  description TEXT    NOT NULL,
  ref_no      TEXT
);

-- Balances and the dashboard are read from the indexes alone.
CREATE INDEX transactions_source ON transactions (source, date, amount);
CREATE INDEX transactions_destination ON transactions (destination, date, amount);
CREATE INDEX transactions_date
  ON transactions (date, created, source, destination, category, subcategory, amount);
CREATE INDEX transactions_category ON transactions (category) WHERE category IS NOT NULL;
CREATE INDEX transactions_subcategory ON transactions (subcategory) WHERE subcategory IS NOT NULL;
CREATE INDEX transactions_import ON transactions (import) WHERE import IS NOT NULL;

CREATE TABLE transaction_tags (
  transaction_no INTEGER NOT NULL,
  tag            INTEGER NOT NULL,
  PRIMARY KEY (transaction_no, tag)
) WITHOUT ROWID;

CREATE INDEX transaction_tags_tag ON transaction_tags (tag);

-- Lower case descriptions in pieces of three characters.
CREATE VIRTUAL TABLE words USING fts5(
  description, content = '', contentless_delete = 1, tokenize = 'trigram case_sensitive 1'
);

-- The pieces themselves.
CREATE VIRTUAL TABLE pieces USING fts5vocab(words, 'row');

CREATE TABLE files (
  -- 0 as on the server, 1 to upload, 2 to delete there.
  state   INTEGER NOT NULL,
  key     INTEGER NOT NULL,
  id      BLOB PRIMARY KEY,
  -- Missing until someone opens it.
  content BLOB
);

-- Fetches of statements from mail. They stay on the device.
CREATE TABLE jobs (id BLOB PRIMARY KEY, value TEXT NOT NULL);
