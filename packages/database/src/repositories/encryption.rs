use std::collections::HashMap;

use async_trait::async_trait;
use networthdb_core::domains::encryption::entities::{
    Phase, RecordKind, SealedChange, SealedFile, SealedRecord, SealedState,
};
use networthdb_core::domains::encryption::repositories::{FinishSeal, SealedRepository};
use networthdb_core::{DomainResult, UserId};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::DbPool;
use crate::repositories::{failed, unreadable};

const WRITE: &str = "database.encryption.write.failed";
const PHASE: &str = "database.encryption.phase.failed";

/// The tables with plaintext records. What else there is goes with the accounts.
const PLAINTEXT: [(RecordKind, &str); 9] = [
    (RecordKind::Account, "accounts"),
    (RecordKind::Category, "categories"),
    (RecordKind::Tag, "tags"),
    (RecordKind::Import, "transaction_imports"),
    (RecordKind::Transaction, "transactions"),
    (RecordKind::RuleGroup, "rule_groups"),
    (RecordKind::Rule, "rules"),
    (RecordKind::Statement, "statements"),
    (RecordKind::MailSource, "mail_sources"),
];

#[derive(Clone)]
pub struct SqlxSealedRepository {
    pool: DbPool,
}

#[derive(FromRow)]
struct RecordRow {
    version: i64,
    kind: i16,
    id: Uuid,
    kid: String,
    sealed: Vec<u8>,
}

impl SqlxSealedRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }

    /// Whether the account was in the phase `from`, and is in `to` now.
    async fn change_phase(
        connection: &mut PgConnection,
        user: UserId,
        from: Phase,
        to: Phase,
    ) -> DomainResult<bool> {
        let changed =
            sqlx::query("UPDATE sealed_accounts SET phase = $2 WHERE user_id = $1 AND phase = $3")
                .bind(user.uuid())
                .bind(to.as_str())
                .bind(from.as_str())
                .execute(connection)
                .await
                .map_err(failed(PHASE))?;
        Ok(changed.rows_affected() > 0)
    }
}

async fn delete_plaintext(connection: &mut PgConnection, user: UserId) -> DomainResult<()> {
    for sql in [
        "DELETE FROM accounts WHERE user_id = $1",
        "DELETE FROM categories WHERE user_id = $1",
        "DELETE FROM tags WHERE user_id = $1",
        "DELETE FROM rule_groups WHERE user_id = $1",
        "DELETE FROM mail_sources WHERE user_id = $1",
        "DELETE FROM client_settings WHERE user_id = $1",
    ] {
        run(connection, user, sql).await?;
    }
    Ok(())
}

async fn delete_sealed(connection: &mut PgConnection, user: UserId) -> DomainResult<()> {
    for sql in [
        "DELETE FROM sealed_records WHERE user_id = $1",
        "DELETE FROM sealed_files WHERE user_id = $1",
    ] {
        run(connection, user, sql).await?;
    }
    Ok(())
}

async fn run(connection: &mut PgConnection, user: UserId, sql: &'static str) -> DomainResult<()> {
    let done = sqlx::query(sql).bind(user.uuid()).execute(connection).await;
    done.map(|_| ()).map_err(failed(PHASE))
}

#[async_trait]
impl SealedRepository for SqlxSealedRepository {
    async fn state(&self, user: UserId) -> DomainResult<Option<SealedState>> {
        let key = "database.encryption.state.failed";
        let row: Option<(String, i64)> =
            sqlx::query_as("SELECT phase, version FROM sealed_accounts WHERE user_id = $1")
                .bind(user.uuid())
                .fetch_optional(&self.pool)
                .await
                .map_err(failed(key))?;
        row.map(|(phase, version)| {
            let phase = phase.parse().map_err(|value| unreadable(key, value))?;
            Ok(SealedState { phase, version })
        })
        .transpose()
    }

    async fn records(
        &self,
        user: UserId,
        version: i64,
        limit: i64,
    ) -> DomainResult<Vec<SealedRecord>> {
        let rows: Vec<RecordRow> = sqlx::query_as(
            "SELECT version, kind, id, kid, sealed FROM sealed_records
             WHERE user_id = $1 AND version > $2 ORDER BY version LIMIT $3",
        )
        .bind(user.uuid())
        .bind(version)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(failed("database.encryption.records.failed"))?;
        Ok(rows
            .into_iter()
            .map(|row| SealedRecord {
                version: row.version,
                kind: row.kind,
                id: row.id,
                kid: row.kid,
                sealed: row.sealed,
            })
            .collect())
    }

    async fn write(
        &self,
        user: UserId,
        changes: &[SealedChange],
    ) -> DomainResult<Option<Vec<Option<i64>>>> {
        let mut transaction = self.pool.begin().await.map_err(failed(WRITE))?;
        // The row is locked until the end, so versions appear in the order in which they are taken
        // and nobody reads past one that is still to come.
        let last: Option<i64> = sqlx::query_scalar(
            "UPDATE sealed_accounts SET version = version + $2
             WHERE user_id = $1 AND phase IN ('sealing', 'sealed') RETURNING version",
        )
        .bind(user.uuid())
        .bind(changes.len() as i64)
        .fetch_optional(&mut *transaction)
        .await
        .map_err(failed(WRITE))?;
        let Some(last) = last else {
            return Ok(None);
        };
        let kinds: Vec<i16> = changes.iter().map(|change| change.kind).collect();
        let ids: Vec<Uuid> = changes.iter().map(|change| change.id).collect();
        let known: Vec<(i16, Uuid, i64)> = sqlx::query_as(
            "SELECT kind, id, version FROM sealed_records
             JOIN unnest($2::smallint[], $3::uuid[]) AS wanted (kind, id) USING (kind, id)
             WHERE user_id = $1",
        )
        .bind(user.uuid())
        .bind(&kinds)
        .bind(&ids)
        .fetch_all(&mut *transaction)
        .await
        .map_err(failed(WRITE))?;
        let known: HashMap<(i16, Uuid), i64> = known
            .into_iter()
            .map(|(kind, id, version)| ((kind, id), version))
            .collect();

        let mut version = last - changes.len() as i64;
        let mut versions = Vec::with_capacity(changes.len());
        let mut accepted = Vec::with_capacity(changes.len());
        for change in changes {
            let is_known = known.get(&(change.kind, change.id));
            if is_known.is_none_or(|known| *known == change.base) {
                version += 1;
                versions.push(Some(version));
                accepted.push(change);
            } else {
                versions.push(None);
            }
        }
        let column = |value: fn(&SealedChange) -> &str| -> Vec<&str> {
            accepted.iter().map(|change| value(change)).collect()
        };
        sqlx::query(
            "INSERT INTO sealed_records (updated_at, version, user_id, id, kind, kid, sealed)
             SELECT now(), version, $1, id, kind, kid, sealed
             FROM unnest($2::bigint[], $3::uuid[], $4::smallint[], $5::text[], $6::bytea[])
               AS new (version, id, kind, kid, sealed)
             ON CONFLICT (user_id, kind, id) DO UPDATE SET updated_at = excluded.updated_at,
               version = excluded.version, kid = excluded.kid, sealed = excluded.sealed",
        )
        .bind(user.uuid())
        .bind(versions.iter().flatten().copied().collect::<Vec<i64>>())
        .bind(accepted.iter().map(|change| change.id).collect::<Vec<_>>())
        .bind(
            accepted
                .iter()
                .map(|change| change.kind)
                .collect::<Vec<_>>(),
        )
        .bind(column(|change| &change.kid))
        .bind(
            accepted
                .iter()
                .map(|change| change.sealed.as_slice())
                .collect::<Vec<_>>(),
        )
        .execute(&mut *transaction)
        .await
        .map_err(failed(WRITE))?;
        transaction.commit().await.map_err(failed(WRITE))?;
        Ok(Some(versions))
    }

    async fn file(&self, user: UserId, id: Uuid) -> DomainResult<Option<SealedFile>> {
        let row: Option<(String, Vec<u8>)> =
            sqlx::query_as("SELECT kid, sealed FROM sealed_files WHERE user_id = $1 AND id = $2")
                .bind(user.uuid())
                .bind(id)
                .fetch_optional(&self.pool)
                .await
                .map_err(failed("database.encryption.file.failed"))?;
        Ok(row.map(|(kid, sealed)| SealedFile { kid, sealed }))
    }

    async fn put_file(&self, user: UserId, id: Uuid, file: &SealedFile) -> DomainResult<bool> {
        let stored = sqlx::query(
            "INSERT INTO sealed_files (updated_at, user_id, id, kid, sealed)
             SELECT now(), user_id, $2, $3, $4 FROM sealed_accounts
             WHERE user_id = $1 AND phase IN ('sealing', 'sealed') FOR SHARE
             ON CONFLICT (user_id, id) DO UPDATE SET updated_at = excluded.updated_at,
               kid = excluded.kid, sealed = excluded.sealed",
        )
        .bind(user.uuid())
        .bind(id)
        .bind(&file.kid)
        .bind(&file.sealed)
        .execute(&self.pool)
        .await
        .map_err(failed(WRITE))?;
        Ok(stored.rows_affected() > 0)
    }

    async fn delete_file(&self, user: UserId, id: Uuid) -> DomainResult<bool> {
        let is_open: bool = sqlx::query_scalar(
            "WITH account AS (
               SELECT user_id FROM sealed_accounts
               WHERE user_id = $1 AND phase IN ('sealing', 'sealed') FOR SHARE
             ), deleted AS (
               DELETE FROM sealed_files USING account
               WHERE sealed_files.user_id = account.user_id AND id = $2
             )
             SELECT EXISTS (SELECT FROM account)",
        )
        .bind(user.uuid())
        .bind(id)
        .fetch_one(&self.pool)
        .await
        .map_err(failed(WRITE))?;
        Ok(is_open)
    }

    async fn seal(&self, user: UserId) -> DomainResult<bool> {
        let mut transaction = self.pool.begin().await.map_err(failed(PHASE))?;
        let started = sqlx::query(
            "INSERT INTO sealed_accounts (version, user_id, phase) VALUES (0, $1, 'sealing')
             ON CONFLICT (user_id) DO UPDATE SET phase = 'sealing'
             WHERE sealed_accounts.phase IN ('sealing', 'opened')",
        )
        .bind(user.uuid())
        .execute(&mut *transaction)
        .await
        .map_err(failed(PHASE))?;
        if started.rows_affected() == 0 {
            return Ok(false);
        }
        delete_sealed(&mut transaction, user).await?;
        // The server could not read the mails of an encrypted account.
        let sql = "UPDATE sync_jobs SET finished_at = now(), status = 'cancelled'
                   WHERE user_id = $1 AND status IN ('queued', 'running')";
        run(&mut transaction, user, sql).await?;
        transaction.commit().await.map_err(failed(PHASE))?;
        Ok(true)
    }

    async fn finish_seal(&self, user: UserId) -> DomainResult<FinishSeal> {
        let mut transaction = self.pool.begin().await.map_err(failed(PHASE))?;
        // A takeover, cancellation, or sealed write must wait until the completeness check and
        // plaintext deletion are finished.
        let phase: Option<String> =
            sqlx::query_scalar("SELECT phase FROM sealed_accounts WHERE user_id = $1 FOR UPDATE")
                .bind(user.uuid())
                .fetch_optional(&mut *transaction)
                .await
                .map_err(failed(PHASE))?;
        match phase.as_deref() {
            Some("sealed") => return Ok(FinishSeal::Done),
            Some("sealing") => {}
            _ => return Ok(FinishSeal::WrongPhase),
        }

        let mut missing = 0;
        let settings = "SELECT count(*) FROM client_settings WHERE user_id = $1 AND NOT EXISTS (
              SELECT FROM sealed_records WHERE user_id = $1 AND kind = $2)";
        let files = "SELECT greatest(0,
              (SELECT count(*) FROM statement_files WHERE user_id = $1)
              - (SELECT count(*) FROM sealed_files WHERE user_id = $1 AND $2 = 0))";
        let records = PLAINTEXT.map(|(kind, table)| {
            let sql = format!(
                "SELECT count(*) FROM {table} AS plain WHERE user_id = $1 AND NOT EXISTS (
                   SELECT FROM sealed_records AS sealed
                   WHERE sealed.user_id = $1 AND kind = $2 AND sealed.id = plain.id)"
            );
            (kind as i16, sql)
        });
        let queries = records.into_iter().chain([
            (RecordKind::Settings as i16, settings.to_owned()),
            (0, files.to_owned()),
        ]);
        for (kind, sql) in queries {
            let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
                .bind(user.uuid())
                .bind(kind)
                .fetch_one(&mut *transaction)
                .await
                .map_err(failed("database.encryption.unsealed.failed"))?;
            missing += count.unsigned_abs();
        }
        if missing != 0 {
            return Ok(FinishSeal::Missing(missing));
        }
        run(
            &mut transaction,
            user,
            "UPDATE sealed_accounts SET phase = 'sealed' WHERE user_id = $1",
        )
        .await?;
        delete_plaintext(&mut transaction, user).await?;
        transaction.commit().await.map_err(failed(PHASE))?;
        Ok(FinishSeal::Done)
    }

    async fn cancel_seal(&self, user: UserId) -> DomainResult<bool> {
        let mut transaction = self.pool.begin().await.map_err(failed(PHASE))?;
        let is_done =
            Self::change_phase(&mut transaction, user, Phase::Sealing, Phase::Opened).await?;
        if is_done {
            delete_sealed(&mut transaction, user).await?;
            transaction.commit().await.map_err(failed(PHASE))?;
        }
        Ok(is_done)
    }

    async fn open(&self, user: UserId, version: i64) -> DomainResult<bool> {
        let opened = sqlx::query(
            "UPDATE sealed_accounts SET phase = 'opening'
             WHERE user_id = $1 AND version = $2 AND phase IN ('sealed', 'opening')",
        )
        .bind(user.uuid())
        .bind(version)
        .execute(&self.pool)
        .await
        .map_err(failed(PHASE))?;
        Ok(opened.rows_affected() > 0)
    }

    async fn cancel_open(&self, user: UserId) -> DomainResult<bool> {
        let mut transaction = self.pool.begin().await.map_err(failed(PHASE))?;
        let is_done =
            Self::change_phase(&mut transaction, user, Phase::Opening, Phase::Sealed).await?;
        if is_done {
            delete_plaintext(&mut transaction, user).await?;
            transaction.commit().await.map_err(failed(PHASE))?;
        }
        Ok(is_done)
    }

    async fn finish_open(&self, user: UserId) -> DomainResult<bool> {
        let mut transaction = self.pool.begin().await.map_err(failed(PHASE))?;
        let is_done =
            Self::change_phase(&mut transaction, user, Phase::Opening, Phase::Opened).await?;
        if is_done {
            delete_sealed(&mut transaction, user).await?;
            transaction.commit().await.map_err(failed(PHASE))?;
        }
        Ok(is_done)
    }

    async fn forget(&self, user: UserId) -> DomainResult<()> {
        let sql = "DELETE FROM sealed_accounts WHERE user_id = $1";
        let forgotten = sqlx::query(sql).bind(user.uuid()).execute(&self.pool).await;
        forgotten.map(|_| ()).map_err(failed(PHASE))
    }
}
