//! Throwaway databases for tests that need Postgres.

use networthdb_core::UserId;
use sqlx::{AssertSqlSafe, Connection, PgConnection};
use uuid::Uuid;

use crate::config::connect_options;
use crate::operations::migrate;
use crate::{DbConfig, DbPool, Env, create_pool};

/// A new database on the server of `DB_*`. Call [`drop`](Self::drop) at the end of the test.
pub struct TestDatabase {
    pub config: DbConfig,
    pub pool: DbPool,
    server: DbConfig,
}

impl TestDatabase {
    /// With every migration applied.
    pub async fn migrated() -> Self {
        let database = Self::empty().await;
        migrate::prepare(&database.pool, true)
            .await
            .expect("migrations apply");
        database
    }

    pub async fn empty() -> Self {
        let server = DbConfig::parse(&Env::load()).expect("DB_* variables are set");
        let config = DbConfig {
            database: format!("networthdb_test_{}", Uuid::now_v7().simple()),
            ..server.clone()
        };
        run(&server, format!("CREATE DATABASE {}", config.database)).await;
        Self {
            pool: create_pool(&config),
            config,
            server,
        }
    }

    /// An account for tests that do not sign in.
    pub async fn user(&self, username: &str) -> UserId {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO auth.users (created_at, updated_at, id, username, display_name, role)
             VALUES (now(), now(), $1, $2, decode('00112233445566778899', 'hex'), 'user')",
        )
        .bind(id)
        .bind(username)
        .execute(&self.pool)
        .await
        .expect("user inserted");
        UserId::new(id)
    }

    /// Runs a statement of a test that has no other way to the database.
    pub async fn execute(&self, sql: &'static str) {
        sqlx::query(sql)
            .execute(&self.pool)
            .await
            .expect("the statement runs");
    }

    pub async fn drop(self) {
        self.pool.close().await;
        let name = &self.config.database;
        run(&self.server, format!("DROP DATABASE {name} WITH (FORCE)")).await;
    }
}

async fn run(server: &DbConfig, sql: String) {
    let mut connection = PgConnection::connect_with(&connect_options(server))
        .await
        .expect("Postgres answers");
    sqlx::query(AssertSqlSafe(sql))
        .execute(&mut connection)
        .await
        .expect("statement runs");
}
