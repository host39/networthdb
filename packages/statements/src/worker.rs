//! Linux statement parsing in a short-lived copy of the application process.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ExitCode, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

use networthdb_core::domains::statements::entities::FileFormat;
use networthdb_core::ports::statement_reader::{NamedFile, StatementReading};
use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStdout, Command};
use tokio::sync::{Semaphore, oneshot};
use tokio::time::timeout;

use crate::banks::{self, Variant};
use crate::error::FileError;
use crate::ownership::Owner;
use crate::{archive, read_statement};

pub const STATEMENT_WORKER_ARG: &str = "--internal-statement-worker";
const INPUT_BYTES: usize = 50 * 1024 * 1024;
const REQUEST_BYTES: usize = 1024 * 1024;
const RESPONSE_BYTES: usize = 32 * 1024 * 1024;
const MEMORY_BYTES: u64 = 512 * 1024 * 1024;
const CPU_SECONDS: u64 = 5;
const WALL_TIME: Duration = Duration::from_secs(8);

static EXECUTABLE: OnceLock<PathBuf> = OnceLock::new();
static WORKERS: Semaphore = Semaphore::const_new(2);

/// Enable subprocess parsing before serving requests. On Linux, `/proc/self/exe` refers to the
/// active build even if the package is replaced while it is still running.
pub fn enable_statement_worker(executable: PathBuf) {
    let _ = EXECUTABLE.set(executable);
}

pub fn executable() -> Option<&'static Path> {
    EXECUTABLE.get().map(PathBuf::as_path)
}

#[derive(Deserialize, Serialize)]
struct Card {
    bank: String,
    variant: String,
}

impl From<&Variant> for Card {
    fn from(variant: &Variant) -> Self {
        Self {
            bank: variant.bank.to_owned(),
            variant: variant.name.to_owned(),
        }
    }
}

#[derive(Deserialize, Serialize)]
enum Job {
    Read {
        card: Option<Card>,
        format: FileFormat,
        annual: bool,
        owner: Owner,
        passwords: Vec<String>,
    },
    Unpack {
        passwords: Vec<String>,
    },
}

#[derive(Deserialize, Serialize)]
struct Member {
    name: String,
    bytes: usize,
}

#[derive(Deserialize, Serialize)]
enum Header {
    Statement(Option<StatementReading>),
    Files(Vec<Member>),
    Invalid(FileError),
}

enum Answer {
    Statement(Option<StatementReading>),
    Files(Vec<NamedFile>),
    Invalid(FileError),
}

pub async fn read(
    executable: &'static Path,
    card: Option<&Variant>,
    format: FileFormat,
    annual: bool,
    owner: Owner,
    passwords: Vec<String>,
    bytes: Vec<u8>,
) -> Result<Option<StatementReading>, FileError> {
    let job = Job::Read {
        card: card.map(Card::from),
        format,
        annual,
        owner,
        passwords,
    };
    match run(executable, job, bytes).await? {
        Answer::Statement(statement) => Ok(statement),
        Answer::Invalid(error) => Err(error),
        Answer::Files(_) => Err(FileError::Broken),
    }
}

pub async fn unpack(
    executable: &'static Path,
    passwords: Vec<String>,
    bytes: Vec<u8>,
) -> Result<Vec<NamedFile>, FileError> {
    match run(executable, Job::Unpack { passwords }, bytes).await? {
        Answer::Files(files) => Ok(files),
        Answer::Invalid(error) => Err(error),
        Answer::Statement(_) => Err(FileError::Broken),
    }
}

async fn run(executable: &'static Path, job: Job, bytes: Vec<u8>) -> Result<Answer, FileError> {
    if bytes.len() > INPUT_BYTES {
        return Err(FileError::Broken);
    }
    let header = serde_json::to_vec(&job).map_err(|_| FileError::Broken)?;
    if header.len() > REQUEST_BYTES {
        return Err(FileError::Broken);
    }

    let slot = WORKERS.acquire().await.map_err(|_| FileError::Broken)?;
    let (active, canceled) = oneshot::channel();
    let supervised = tokio::spawn(async move {
        let _slot = slot;
        let child = piped_command(executable)
            .arg(STATEMENT_WORKER_ARG)
            .spawn()
            .map_err(|_| FileError::Broken)?;
        supervise(child, header, bytes, canceled, WALL_TIME).await
    });
    // Dropping this sender also tells the supervisor to stop when the caller is canceled.
    let answer = supervised.await.map_err(|_| FileError::Broken)?;
    drop(active);
    answer
}

fn piped_command(executable: &Path) -> Command {
    let mut command = Command::new(executable);
    command
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    command
}

async fn supervise(
    mut child: Child,
    header: Vec<u8>,
    bytes: Vec<u8>,
    canceled: oneshot::Receiver<()>,
    deadline: Duration,
) -> Result<Answer, FileError> {
    let result = tokio::select! {
        _ = canceled => Err(FileError::Broken),
        result = timeout(deadline, exchange(&mut child, header, bytes)) => {
            result.unwrap_or(Err(FileError::Broken))
        }
    };
    if result.is_err() {
        let _ = child.start_kill();
        let _ = child.wait().await;
    }
    result
}

async fn exchange(child: &mut Child, header: Vec<u8>, bytes: Vec<u8>) -> Result<Answer, FileError> {
    let mut input = child.stdin.take().ok_or(FileError::Broken)?;
    let output = child.stdout.take().ok_or(FileError::Broken)?;
    let send = async move {
        let size = u32::try_from(header.len()).map_err(|_| FileError::Broken)?;
        input.write_u32(size).await.map_err(|_| FileError::Broken)?;
        input
            .write_all(&header)
            .await
            .map_err(|_| FileError::Broken)?;
        input
            .write_all(&bytes)
            .await
            .map_err(|_| FileError::Broken)?;
        Ok(())
    };
    let (_, answer) = tokio::try_join!(send, receive(output))?;
    if !child.wait().await.map_err(|_| FileError::Broken)?.success() {
        return Err(FileError::Broken);
    }
    Ok(answer)
}

async fn receive(mut output: ChildStdout) -> Result<Answer, FileError> {
    let size = output.read_u32().await.map_err(|_| FileError::Broken)? as usize;
    if size > RESPONSE_BYTES {
        return Err(FileError::Broken);
    }
    let mut header = vec![0; size];
    output
        .read_exact(&mut header)
        .await
        .map_err(|_| FileError::Broken)?;
    match serde_json::from_slice(&header).map_err(|_| FileError::Broken)? {
        Header::Statement(statement) => Ok(Answer::Statement(statement)),
        Header::Invalid(error) => Ok(Answer::Invalid(error)),
        Header::Files(members) if members.len() <= archive::MAX_FILES => {
            let mut remaining = archive::MAX_TOTAL_SIZE;
            let mut files = Vec::with_capacity(members.len());
            for member in members {
                remaining = remaining
                    .checked_sub(member.bytes)
                    .ok_or(FileError::Broken)?;
                let mut content = vec![0; member.bytes];
                output
                    .read_exact(&mut content)
                    .await
                    .map_err(|_| FileError::Broken)?;
                files.push(NamedFile {
                    name: member.name,
                    content,
                });
            }
            Ok(Answer::Files(files))
        }
        Header::Files(_) => Err(FileError::Broken),
    }
}

/// Run the internal command before starting Tokio, the HTTP server, or the desktop shell.
pub fn run_statement_worker() -> ExitCode {
    if serve().is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn serve() -> Result<(), FileError> {
    for (resource, maximum) in [
        (Resource::As, MEMORY_BYTES),
        (Resource::Cpu, CPU_SECONDS),
        (Resource::Core, 0),
    ] {
        let inherited = getrlimit(resource);
        let maximum = inherited
            .maximum
            .map_or(maximum, |limit| limit.min(maximum));
        let current = inherited
            .current
            .map_or(maximum, |limit| limit.min(maximum));
        setrlimit(
            resource,
            Rlimit {
                current: Some(current),
                maximum: Some(maximum),
            },
        )
        .map_err(|_| FileError::Broken)?;
    }

    let mut input = io::stdin().lock();
    let mut size = [0; 4];
    input.read_exact(&mut size).map_err(|_| FileError::Broken)?;
    let size = u32::from_be_bytes(size) as usize;
    if size > REQUEST_BYTES {
        return Err(FileError::Broken);
    }
    let mut header = vec![0; size];
    input
        .read_exact(&mut header)
        .map_err(|_| FileError::Broken)?;
    let job = serde_json::from_slice(&header).map_err(|_| FileError::Broken)?;
    let mut content = Vec::new();
    input
        .take(INPUT_BYTES as u64 + 1)
        .read_to_end(&mut content)
        .map_err(|_| FileError::Broken)?;
    if content.len() > INPUT_BYTES {
        return Err(FileError::Broken);
    }
    let parsed = match job {
        Job::Read {
            card,
            format,
            annual,
            owner,
            passwords,
        } => {
            let card = card.and_then(|card| banks::find(&card.bank, Some(&card.variant)));
            read_statement(card, format, annual, &content, &passwords, &owner)
                .map(Answer::Statement)
        }
        Job::Unpack { passwords } => archive::members(&content, &passwords).map(Answer::Files),
    };
    reply(parsed.unwrap_or_else(Answer::Invalid))
}

fn reply(answer: Answer) -> Result<(), FileError> {
    let (header, files) = match answer {
        Answer::Statement(statement) => (Header::Statement(statement), Vec::new()),
        Answer::Files(files) => {
            let members = files
                .iter()
                .map(|file| Member {
                    name: file.name.clone(),
                    bytes: file.content.len(),
                })
                .collect();
            (Header::Files(members), files)
        }
        Answer::Invalid(error) => (Header::Invalid(error), Vec::new()),
    };
    let header = serde_json::to_vec(&header).map_err(|_| FileError::Broken)?;
    if header.len() > RESPONSE_BYTES {
        return Err(FileError::Broken);
    }
    let size = u32::try_from(header.len()).map_err(|_| FileError::Broken)?;
    let mut output = io::stdout().lock();
    output
        .write_all(&size.to_be_bytes())
        .map_err(|_| FileError::Broken)?;
    output.write_all(&header).map_err(|_| FileError::Broken)?;
    for file in files {
        output
            .write_all(&file.content)
            .map_err(|_| FileError::Broken)?;
    }
    output.flush().map_err(|_| FileError::Broken)
}

#[cfg(test)]
mod tests {
    use super::*;

    use rustix::io::Errno;
    use rustix::process::{Pid, test_kill_process};

    async fn assert_reaped(cancel: bool) {
        let process = piped_command(Path::new("/bin/sleep"))
            .arg("30")
            .spawn()
            .expect("ordinary sleeping subprocess");
        let pid = i32::try_from(process.id().expect("PID")).expect("PID fits i32");
        let pid = Pid::from_raw(pid).expect("positive PID");
        let (active, canceled) = oneshot::channel();
        if cancel {
            let _ = active.send(());
        }
        let result = supervise(
            process,
            Vec::new(),
            Vec::new(),
            canceled,
            Duration::from_millis(50),
        )
        .await;
        assert!(matches!(result, Err(FileError::Broken)));
        assert_eq!(test_kill_process(pid), Err(Errno::SRCH));
    }

    #[tokio::test]
    async fn reaps_a_worker_after_timeout() {
        assert_reaped(false).await;
    }

    #[tokio::test]
    async fn reaps_a_worker_when_the_caller_cancels() {
        assert_reaped(true).await;
    }
}
