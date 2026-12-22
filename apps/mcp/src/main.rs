use std::io::Write;
use std::process::ExitCode;

use networthdb_mcp::{Client, ClientError, Server};
use tokio::io::{BufReader, stdin, stdout};

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // stdout belongs to the protocol; clients show stderr to the user.
            let _ = writeln!(std::io::stderr(), "networthdb-mcp: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let variable = |name| std::env::var(name).map_err(|_| ClientError::Missing(name));
    let client = Client::new(&variable("NETWORTHDB_URL")?, &variable("NETWORTHDB_TOKEN")?)?;
    Server::new(client)
        .run(BufReader::new(stdin()), stdout())
        .await?;
    Ok(())
}
