use std::io::Write;
use std::process::ExitCode;
use std::sync::Arc;

use networthdb_core::BoxError;
use networthdb_database::operations::migrate;
use networthdb_database::{DbConfig, Env, EnvParser};
use networthdb_import::{Destination, OldKey, SourceConfig, UserReport, filestore, run};
use networthdb_security::AesSecretBox;
use rsauth::{AuthConfig, RsAuth};

#[tokio::main]
async fn main() -> Result<ExitCode, BoxError> {
    let mut args = std::env::args_os().skip(1);
    let replace = match (args.next(), args.next()) {
        (None, None) => false,
        (Some(flag), None) if flag == "--replace" => true,
        _ => return Err("usage: networthdb-import [--replace]".into()),
    };
    let env = Env::load();
    let source = source(&env)?;
    let destination = destination(&env, replace).await?;
    let reports = run(source, &destination).await?;
    print(&reports, &mut std::io::stdout().lock())?;
    let clean = reports.iter().all(|report| report.differences.is_empty());
    Ok(if clean {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn source(env: &Env) -> Result<SourceConfig, BoxError> {
    let mut parser = EnvParser::new(env);
    let database = parser.required("SOURCE_DATABASE_URL").parse();
    if database.is_err() {
        parser.reject("SOURCE_DATABASE_URL");
    }
    let path = parser.optional("SOURCE_FILESTORE");
    let key = parser.optional("SOURCE_SECRET");
    parser.finish("import.env.invalid")?;
    Ok(SourceConfig {
        database: database?,
        filestore: path.as_deref().map(filestore).transpose()?,
        key: key.as_deref().map(OldKey::parse).transpose()?,
    })
}

/// Reads the variables of the server.
async fn destination(env: &Env, replace: bool) -> Result<Destination, BoxError> {
    let mut parser = EnvParser::new(env);
    let secrets = AesSecretBox::parse(&parser.required("SECRET_KEY"));
    if secrets.is_err() {
        parser.reject("SECRET_KEY");
    }
    parser.finish("import.env.invalid")?;
    // The import signs nobody in, so it cannot pass a second factor.
    let mut auth = env.vars().clone();
    auth.retain(|name, _| !name.starts_with("AUTH_MFA"));

    let pool = networthdb_database::create_pool(&DbConfig::parse(env)?);
    migrate::prepare(&pool, true).await?;
    let auth = RsAuth::builder()
        .pool(pool.clone())
        .config(AuthConfig::parse(&auth)?)
        .build()
        .await?;
    Ok(Destination {
        pool,
        auth,
        secrets: Arc::new(secrets?),
        replace,
    })
}

fn print(reports: &[UserReport], out: &mut impl Write) -> std::io::Result<()> {
    for report in reports {
        let counts = &report.counts;
        writeln!(out, "{}", report.username)?;
        writeln!(
            out,
            "  {} accounts, {} transactions, {} categories, {} tags, {} rules, {} statements, {} files",
            counts.accounts,
            counts.transactions,
            counts.categories,
            counts.tags,
            counts.rules,
            counts.statements,
            counts.files
        )?;
        if let Some(token) = &report.enrollment {
            writeln!(out, "  enrollment token, shown once: {token}")?;
        }
        for note in &report.notes {
            writeln!(out, "  note: {note}")?;
        }
        for difference in &report.differences {
            writeln!(out, "  DIFFERENCE: {difference}")?;
        }
    }
    Ok(())
}
