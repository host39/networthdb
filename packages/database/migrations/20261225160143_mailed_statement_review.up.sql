CREATE TABLE statement_mail (
  size       bigint NOT NULL CHECK (size > 0),
  id         uuid   PRIMARY KEY,
  user_id    uuid   NOT NULL,
  account_id uuid   NOT NULL,
  digest     bytea  NOT NULL,
  -- The sender, file name and content are sealed with SECRET_KEY.
  info       bytea  NOT NULL,
  content    bytea  NOT NULL,
  UNIQUE (user_id, account_id, digest),
  FOREIGN KEY (user_id, account_id) REFERENCES accounts (user_id, id) ON DELETE CASCADE
);

ALTER TABLE statement_mail ALTER COLUMN content SET STORAGE EXTERNAL;
