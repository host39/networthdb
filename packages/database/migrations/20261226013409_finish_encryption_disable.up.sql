-- Only completed opens have no sealed content left. Their marker disappears in
-- the same transaction as the vault, including after a lost response or restart.
ALTER TABLE sealed_accounts
  ADD COLUMN opened_vault_user_id uuid
    GENERATED ALWAYS AS (CASE WHEN phase = 'opened' THEN user_id END) STORED,
  ADD CONSTRAINT sealed_accounts_opened_vault_fkey
    FOREIGN KEY (opened_vault_user_id) REFERENCES auth.vaults (user_id)
    ON DELETE CASCADE NOT VALID;

CREATE INDEX sealed_accounts_opened_vault_idx ON sealed_accounts (opened_vault_user_id)
  WHERE opened_vault_user_id IS NOT NULL;

-- Check old completed markers through the foreign key. An older server may
-- have committed the vault deletion without clearing its marker. Both changes
-- to the phase take place inside this migration's transaction.
DO $$
DECLARE
  account_id uuid;
  failed_constraint text;
BEGIN
  FOR account_id IN
    SELECT user_id FROM sealed_accounts WHERE phase = 'opened'
  LOOP
    UPDATE sealed_accounts SET phase = 'opening' WHERE user_id = account_id;
    BEGIN
      UPDATE sealed_accounts SET phase = 'opened' WHERE user_id = account_id;
    EXCEPTION WHEN foreign_key_violation THEN
      GET STACKED DIAGNOSTICS failed_constraint = CONSTRAINT_NAME;
      IF failed_constraint <> 'sealed_accounts_opened_vault_fkey' THEN
        RAISE;
      END IF;
      DELETE FROM sealed_accounts WHERE user_id = account_id;
    END;
  END LOOP;
END
$$;

ALTER TABLE sealed_accounts VALIDATE CONSTRAINT sealed_accounts_opened_vault_fkey;
