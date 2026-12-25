//! Creates a database-specific reporting role with `SELECT` on registered tables.

use sqlx::{AssertSqlSafe, Postgres, Transaction};

use crate::operations::describe::SCHEMA_TABLES;
use crate::types::{DbPool, ReadonlyConfig};

const STATEMENT_TIMEOUT: &str = "30s";
const IDENTIFIER_LIMIT: usize = 63;

/// Hands the password to the server as a bound value, readable until the transaction ends. sqlx
/// logs the text of every statement at `debug`, and of slow ones at `warn`, but never the bound
/// values.
const SET_PASSWORD: &str = "SELECT set_config('migrate.readonly_password', $1, true)";

// PostgreSQL roles are shared by every database. Shared dependencies identify ownership and
// grants in other databases even when the current user cannot query those databases directly.
const CHECK_ROLE: &str = "
    SELECT candidate.rolsuper OR candidate.rolcreatedb OR candidate.rolcreaterole
        OR candidate.rolreplication OR candidate.rolbypassrls OR NOT candidate.rolcanlogin
        OR candidate.rolname = current_user OR candidate.oid = target.datdba
        OR EXISTS (
            SELECT FROM pg_catalog.pg_auth_members WHERE member = candidate.oid
        )
        OR EXISTS (
            SELECT FROM pg_catalog.pg_shdepend AS dependency
            WHERE dependency.refclassid = 'pg_catalog.pg_authid'::regclass
                AND dependency.refobjid = candidate.oid
                AND (
                    (dependency.dbid <> 0 AND dependency.dbid <> target.oid)
                    OR (dependency.classid = 'pg_catalog.pg_database'::regclass
                        AND dependency.objid <> target.oid)
                )
        )
    FROM pg_catalog.pg_roles AS candidate
    JOIN pg_catalog.pg_database AS target ON target.datname = current_database()
    WHERE candidate.rolname = $1";

const PUBLIC_CONNECT: &str = "
    SELECT EXISTS (
        SELECT FROM pg_catalog.pg_database AS target,
            pg_catalog.aclexplode(COALESCE(target.datacl, pg_catalog.acldefault('d', target.datdba))) AS acl
        WHERE target.datname = current_database() AND acl.grantee = 0 AND acl.privilege_type = 'CONNECT'
    )";

#[derive(Debug, thiserror::Error)]
pub enum GrantError {
    #[error("database.readonly.invalid-identifier")]
    InvalidIdentifier,
    #[error("database.readonly.unknown-omitted-column")]
    UnknownOmittedColumn,
    #[error("database.readonly.no-selectable-columns")]
    NoSelectableColumns,
    #[error("database.readonly.role-unavailable")]
    RoleUnavailable,
    #[error("database.readonly.public-connect")]
    PublicConnect,
    #[error("database.readonly.query.failed")]
    Query(#[from] sqlx::Error),
}

/// `GRANT SELECT` for one table, limited to the columns that are not omitted.
fn select_grant(
    role: &str,
    table: &str,
    all_columns: &[String],
    omitted_columns: &[&str],
) -> Result<String, GrantError> {
    let quoted_table = quote(table)?;
    if omitted_columns.is_empty() {
        return Ok(format!("GRANT SELECT ON TABLE {quoted_table} TO {role};"));
    }

    if omitted_columns
        .iter()
        .any(|omitted| !all_columns.iter().any(|column| column == omitted))
    {
        return Err(GrantError::UnknownOmittedColumn);
    }

    let selectable = all_columns
        .iter()
        .filter(|column| !omitted_columns.contains(&column.as_str()))
        .map(|column| quote(column))
        .collect::<Result<Vec<_>, _>>()?;
    if selectable.is_empty() {
        return Err(GrantError::NoSelectableColumns);
    }

    Ok(format!(
        "GRANT SELECT ({}) ON {quoted_table} TO {role};",
        selectable.join(", ")
    ))
}

/// Statements that assign the database and table privileges in one transaction.
/// `table_grants` sit between the blanket revoke and the default privileges.
fn statements(database: &str, role: &str, table_grants: Vec<String>) -> Vec<String> {
    let mut statements = vec![
        format!("REVOKE CONNECT ON DATABASE {database} FROM PUBLIC;"),
        format!("GRANT CONNECT ON DATABASE {database} TO {role};"),
        format!("GRANT USAGE ON SCHEMA public TO {role};"),
        format!("REVOKE SELECT ON ALL TABLES IN SCHEMA public FROM {role};"),
    ];
    statements.extend(table_grants);
    statements.extend([
        format!("GRANT SELECT ON ALL SEQUENCES IN SCHEMA public TO {role};"),
        format!("ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT ON SEQUENCES TO {role};"),
        format!("ALTER ROLE {role} SET default_transaction_read_only = on;"),
        format!("ALTER ROLE {role} SET statement_timeout = '{STATEMENT_TIMEOUT}';"),
        "REVOKE ALL ON FUNCTION pg_catalog.pg_sleep(double precision) FROM PUBLIC;".to_owned(),
        "REVOKE ALL ON FUNCTION pg_catalog.pg_terminate_backend(integer, bigint) FROM PUBLIC;"
            .to_owned(),
        format!("REVOKE ALL ON FUNCTION pg_catalog.pg_sleep(double precision) FROM {role};"),
        format!(
            "REVOKE ALL ON FUNCTION pg_catalog.pg_terminate_backend(integer, bigint) FROM {role};"
        ),
    ]);
    statements
}

/// Applies every statement for the tables in `SCHEMA_TABLES`.
pub async fn grant(
    pool: &DbPool,
    database: &str,
    config: &ReadonlyConfig,
) -> Result<(), GrantError> {
    let database = quote(database)?;
    let role = quote(&config.username)?;
    let mut table_grants = Vec::with_capacity(SCHEMA_TABLES.len());
    for table in SCHEMA_TABLES {
        let omitted: Vec<&str> = table
            .omitted_columns
            .iter()
            .map(|column| column.name)
            .collect();
        let columns = if omitted.is_empty() {
            Vec::new()
        } else {
            columns(pool, table.name).await?
        };
        table_grants.push(select_grant(&role, table.name, &columns, &omitted)?);
    }

    let mut transaction = pool.begin().await?;
    let existing = check_role(&mut transaction, &config.username).await?;
    if !existing {
        let create = format!(
            "CREATE ROLE {role} LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS"
        );
        sqlx::raw_sql(AssertSqlSafe(create))
            .execute(&mut *transaction)
            .await?;
    }

    sqlx::query(SET_PASSWORD)
        .bind(&config.password)
        .execute(&mut *transaction)
        .await?;
    let password = format!(
        "DO $$ BEGIN EXECUTE format('ALTER ROLE {role} WITH PASSWORD %L', current_setting('migrate.readonly_password')); END $$;"
    );
    sqlx::raw_sql(AssertSqlSafe(password))
        .execute(&mut *transaction)
        .await?;
    // The catalog change serializes updates to an existing role across databases. Recheck
    // privileges before committing the new password in case another database claimed the role.
    if existing {
        check_role(&mut transaction, &config.username).await?;
    }
    for statement in statements(&database, &role, table_grants) {
        sqlx::raw_sql(AssertSqlSafe(statement))
            .execute(&mut *transaction)
            .await?;
    }
    let public_connect: bool = sqlx::query_scalar(PUBLIC_CONNECT)
        .fetch_one(&mut *transaction)
        .await?;
    if public_connect {
        return Err(GrantError::PublicConnect);
    }
    transaction.commit().await?;
    Ok(())
}

async fn check_role(
    transaction: &mut Transaction<'_, Postgres>,
    username: &str,
) -> Result<bool, GrantError> {
    let reserved: Option<bool> = sqlx::query_scalar(CHECK_ROLE)
        .bind(username)
        .fetch_optional(&mut **transaction)
        .await?;
    match reserved {
        Some(true) => Err(GrantError::RoleUnavailable),
        Some(false) => Ok(true),
        None => Ok(false),
    }
}

async fn columns(pool: &DbPool, table: &str) -> Result<Vec<String>, GrantError> {
    let names = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = $1 ORDER BY ordinal_position",
    )
    .bind(table)
    .fetch_all(pool)
    .await?;
    Ok(names)
}

fn quote(identifier: &str) -> Result<String, GrantError> {
    if valid_identifier(identifier) {
        Ok(format!("\"{identifier}\""))
    } else {
        Err(GrantError::InvalidIdentifier)
    }
}

pub(crate) fn valid_identifier(identifier: &str) -> bool {
    let mut chars = identifier.chars();
    let valid_start = chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_');
    valid_start
        && identifier.len() <= IDENTIFIER_LIMIT
        && chars.all(|rest| rest.is_ascii_alphanumeric() || rest == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    use sqlx::{Connection, PgConnection};

    use crate::config::connect_options;
    use crate::testing::TestDatabase;
    use crate::{DbConfig, Env};

    const ROLE: &str = "\"networthdb_readonly\"";

    fn sql() -> String {
        statements("\"networthdb\"", ROLE, Vec::new()).join("\n")
    }

    fn names(columns: &[&str]) -> Vec<String> {
        columns.iter().map(|column| (*column).to_owned()).collect()
    }

    async fn connect_readonly(
        database: &DbConfig,
        config: &ReadonlyConfig,
    ) -> Result<PgConnection, sqlx::Error> {
        let options = connect_options(database)
            .username(&config.username)
            .password(&config.password);
        PgConnection::connect_with(&options).await
    }

    #[tokio::test]
    #[ignore = "requires Postgres; see the local checks in CLAUDE.md"]
    async fn restricts_reporting_roles_to_their_databases() -> Result<(), networthdb_core::BoxError>
    {
        let first = TestDatabase::migrated().await;
        let second = TestDatabase::migrated().await;
        let first_role = ReadonlyConfig::parse(
            &Env::from([("DB_READONLY_PASSWORD", r"first'password\'$$")]),
            &first.config.database,
        )?
        .expect("role enabled");
        let second_role = ReadonlyConfig::parse(
            &Env::from([("DB_READONLY_PASSWORD", "second-password")]),
            &second.config.database,
        )?
        .expect("role enabled");
        grant(&first.pool, &first.config.database, &first_role).await?;
        grant(&second.pool, &second.config.database, &second_role).await?;
        grant(&first.pool, &first.config.database, &first_role).await?;

        let collision = ReadonlyConfig {
            username: first_role.username.clone(),
            password: second_role.password.clone(),
        };
        assert!(matches!(
            grant(&second.pool, &second.config.database, &collision).await,
            Err(GrantError::RoleUnavailable)
        ));

        for (database, other, role) in [
            (&first.config, &second.config, &first_role),
            (&second.config, &first.config, &second_role),
        ] {
            let mut connection = connect_readonly(database, role).await?;
            let user: String = sqlx::query_scalar("SELECT current_user::text")
                .fetch_one(&mut connection)
                .await?;
            assert_eq!(user, role.username);
            sqlx::query("SELECT id FROM public.accounts LIMIT 1")
                .fetch_optional(&mut connection)
                .await?;
            assert!(
                sqlx::query("SELECT secrets FROM public.accounts LIMIT 1")
                    .fetch_optional(&mut connection)
                    .await
                    .is_err()
            );
            connection.close().await?;

            let denied = connect_readonly(other, role)
                .await
                .expect_err("connection to the other database must fail");
            let code = denied.as_database_error().and_then(|error| error.code());
            assert_eq!(code.as_deref(), Some("42501"));
        }

        first.drop().await;
        second.drop().await;
        let server = DbConfig::parse(&Env::load())?;
        let mut connection = PgConnection::connect_with(&connect_options(&server)).await?;
        let roles = format!(
            "DROP ROLE {}, {}",
            quote(&first_role.username)?,
            quote(&second_role.username)?
        );
        sqlx::raw_sql(AssertSqlSafe(roles))
            .execute(&mut connection)
            .await?;
        connection.close().await?;
        Ok(())
    }

    #[test]
    fn includes_read_only_grants_and_session_limits() {
        let sql = sql();
        assert!(sql.contains("REVOKE CONNECT ON DATABASE \"networthdb\" FROM PUBLIC"));
        assert!(
            sql.contains("GRANT CONNECT ON DATABASE \"networthdb\" TO \"networthdb_readonly\"")
        );
        assert!(
            sql.contains(
                "REVOKE SELECT ON ALL TABLES IN SCHEMA public FROM \"networthdb_readonly\""
            )
        );
        assert!(!sql.contains("GRANT SELECT ON TABLES"));
        assert!(sql.contains("default_transaction_read_only = on"));
        assert!(sql.contains("statement_timeout = '30s'"));
        assert!(
            sql.contains(
                "REVOKE ALL ON FUNCTION pg_catalog.pg_sleep(double precision) FROM PUBLIC"
            )
        );
    }

    #[test]
    fn grants_only_non_omitted_columns() {
        let statement =
            select_grant(ROLE, "users", &names(&["id", "token"]), &["token"]).expect("valid");
        assert_eq!(
            statement,
            "GRANT SELECT (\"id\") ON \"users\" TO \"networthdb_readonly\";"
        );
    }

    #[test]
    fn grants_full_table_when_nothing_is_omitted() {
        let statement = select_grant(ROLE, "teams", &names(&["id"]), &[]).expect("valid");
        assert_eq!(
            statement,
            "GRANT SELECT ON TABLE \"teams\" TO \"networthdb_readonly\";"
        );
    }

    #[test]
    fn rejects_unknown_omitted_columns() {
        let error = select_grant(ROLE, "users", &names(&["id"]), &["token"]).expect_err("invalid");
        assert_eq!(
            error.to_string(),
            "database.readonly.unknown-omitted-column"
        );
    }

    #[test]
    fn rejects_omitting_every_column() {
        let error =
            select_grant(ROLE, "users", &names(&["token"]), &["token"]).expect_err("invalid");
        assert_eq!(error.to_string(), "database.readonly.no-selectable-columns");
    }

    #[test]
    fn rejects_invalid_identifiers() {
        let error = select_grant(ROLE, "bad-name", &names(&["id"]), &["id"]).expect_err("invalid");
        assert_eq!(error.to_string(), "database.readonly.invalid-identifier");
    }

    #[test]
    fn refuses_names_postgres_would_truncate() {
        assert!(!valid_identifier(&"a".repeat(IDENTIFIER_LIMIT + 1)));
    }
}
