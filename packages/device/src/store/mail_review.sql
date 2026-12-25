-- Mail attachments are local to the device that fetched them, until accepted as statements.
CREATE TABLE statement_mail (
  id         BLOB PRIMARY KEY,
  user_id    BLOB    NOT NULL,
  account_id BLOB    NOT NULL,
  size       INTEGER NOT NULL CHECK (size > 0),
  digest     BLOB    NOT NULL,
  info       TEXT    NOT NULL,
  content    BLOB    NOT NULL,
  UNIQUE (user_id, account_id, digest)
);
