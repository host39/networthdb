//! HTTP server and one-shot commands: `migrate`, and `opaque-setup`, which prints a new value for
//! `AUTH_OPAQUE_SETUP`.

use std::io::Write;
use std::process::ExitCode;

use networthdb_api::helpers::bootstrap::ApiContext;
use networthdb_api::helpers::serve::{Limits, serve as serve_app};
use networthdb_core::BoxError;
use networthdb_database::operations::migrate;
#[cfg(target_os = "linux")]
use networthdb_statements::{STATEMENT_WORKER_ARG, enable_statement_worker, run_statement_worker};
use tokio::net::TcpListener;

fn main() -> Result<ExitCode, BoxError> {
    #[cfg(target_os = "linux")]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|argument| argument == STATEMENT_WORKER_ARG)
    {
        return Ok(run_statement_worker());
    }
    entry()
}

#[tokio::main]
async fn entry() -> Result<ExitCode, BoxError> {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next()) {
        (None, None) => {
            #[cfg(target_os = "linux")]
            enable_statement_worker("/proc/self/exe".into());
            Ok(run().await)
        }
        (Some(command), None) if command == "migrate" => Ok(migrate::execute().await),
        (Some(command), None) if command == "opaque-setup" => {
            writeln!(std::io::stdout(), "{}", rsauth::opaque::generate_setup())?;
            Ok(ExitCode::SUCCESS)
        }
        _ => Err("usage: server [migrate | opaque-setup]".into()),
    }
}

async fn run() -> ExitCode {
    let context = match ApiContext::create().await {
        Ok(context) => context,
        Err(error) => {
            #[expect(
                clippy::print_stderr,
                reason = "the logger is not installed yet, so stderr is the only output"
            )]
            {
                eprintln!("api.server.start.failed {error}");
            }
            return ExitCode::FAILURE;
        }
    };

    match serve(context).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(error = %error, "api.server.failed");
            ExitCode::FAILURE
        }
    }
}

async fn serve(context: ApiContext) -> Result<(), BoxError> {
    let ApiContext { config, app, db } = context;
    let listener = TcpListener::bind((config.host.as_str(), config.port)).await?;
    tracing::info!(
        host = config.host,
        port = config.port,
        environment = %config.environment,
        "api.server.listening"
    );

    serve_app(listener, app, Limits::default(), shutdown()).await?;

    db.close().await;
    tracing::info!("api.server.stopped");
    Ok(())
}

/// Resolves on Ctrl+C or SIGTERM so in-flight requests can finish.
async fn shutdown() {
    let interrupt = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::warn!(error = %error, "api.server.signal.unavailable");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = interrupt => tracing::info!(signal = "SIGINT", "api.server.shutdown"),
        () = terminate => tracing::info!(signal = "SIGTERM", "api.server.shutdown"),
    }
}
