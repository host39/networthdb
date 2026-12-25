//! The frame protocol for statement parsing in a short-lived process.

#[cfg(target_os = "android")]
use std::fs::File;
#[cfg(target_os = "android")]
use std::future::Future;
use std::io::{Read, Write};
#[cfg(target_os = "android")]
use std::os::fd::OwnedFd;
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};
#[cfg(target_os = "android")]
use std::pin::Pin;
#[cfg(target_os = "linux")]
use std::process::{ExitCode, Stdio};
use std::sync::OnceLock;
#[cfg(target_os = "linux")]
use std::time::Duration;

use networthdb_core::domains::statements::entities::FileFormat;
use networthdb_core::ports::statement_reader::{NamedFile, StatementReading};
use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
#[cfg(target_os = "android")]
use tokio::net::unix::pipe::pipe;
#[cfg(target_os = "linux")]
use tokio::process::{Child, Command};
#[cfg(target_os = "linux")]
use tokio::sync::{Semaphore, oneshot};
#[cfg(target_os = "linux")]
use tokio::time::timeout;

use crate::banks::{self, Variant};
use crate::error::FileError;
use crate::ownership::Owner;
use crate::{archive, read_statement};

#[cfg(target_os = "linux")]
pub const STATEMENT_WORKER_ARG: &str = "--internal-statement-worker";
const INPUT_BYTES: usize = 50 * 1024 * 1024;
const REQUEST_BYTES: usize = 1024 * 1024;
const RESPONSE_BYTES: usize = 32 * 1024 * 1024;
#[cfg(target_os = "linux")]
const MEMORY_BYTES: u64 = 512 * 1024 * 1024;
const CPU_SECONDS: u64 = 5;
#[cfg(target_os = "linux")]
const WALL_TIME: Duration = Duration::from_secs(8);

#[cfg(target_os = "linux")]
static EXECUTABLE: OnceLock<PathBuf> = OnceLock::new();
#[cfg(target_os = "linux")]
static WORKERS: Semaphore = Semaphore::const_new(2);

#[cfg(target_os = "android")]
pub type AndroidStatementWorkerFuture = Pin<Box<dyn Future<Output = std::io::Result<()>> + Send>>;
#[cfg(target_os = "android")]
type AndroidStatementWorker = fn(OwnedFd, OwnedFd) -> AndroidStatementWorkerFuture;
#[cfg(target_os = "android")]
static ANDROID_WORKER: OnceLock<AndroidStatementWorker> = OnceLock::new();

/// Installs the Android shell's isolated-service transport. A missing transport rejects the file.
#[cfg(target_os = "android")]
pub fn enable_android_statement_worker(run: AndroidStatementWorker) {
    let _ = ANDROID_WORKER.set(run);
}

/// Enable subprocess parsing before serving requests. On Linux, `/proc/self/exe` refers to the
/// active build even if the package is replaced while it is still running.
#[cfg(target_os = "linux")]
pub fn enable_statement_worker(executable: PathBuf) {
    let _ = EXECUTABLE.set(executable);
}

#[cfg(target_os = "linux")]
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
    match run(job, bytes).await? {
        Answer::Statement(statement) => Ok(statement),
        Answer::Invalid(error) => Err(error),
        Answer::Files(_) => Err(FileError::Broken),
    }
}

pub async fn unpack(passwords: Vec<String>, bytes: Vec<u8>) -> Result<Vec<NamedFile>, FileError> {
    match run(Job::Unpack { passwords }, bytes).await? {
        Answer::Files(files) => Ok(files),
        Answer::Invalid(error) => Err(error),
        Answer::Statement(_) => Err(FileError::Broken),
    }
}

async fn run(job: Job, bytes: Vec<u8>) -> Result<Answer, FileError> {
    if bytes.len() > INPUT_BYTES {
        return Err(FileError::Broken);
    }
    let header = serde_json::to_vec(&job).map_err(|_| FileError::Broken)?;
    if header.len() > REQUEST_BYTES {
        return Err(FileError::Broken);
    }
    run_worker(header, bytes).await
}

#[cfg(target_os = "android")]
async fn run_worker(header: Vec<u8>, bytes: Vec<u8>) -> Result<Answer, FileError> {
    let worker = ANDROID_WORKER.get().ok_or(FileError::Broken)?;
    let (input, remote_input) = pipe().map_err(|_| FileError::Broken)?;
    let (remote_output, output) = pipe().map_err(|_| FileError::Broken)?;
    let remote_input = remote_input
        .into_blocking_fd()
        .map_err(|_| FileError::Broken)?;
    let remote_output = remote_output
        .into_blocking_fd()
        .map_err(|_| FileError::Broken)?;
    let run = async {
        worker(remote_input, remote_output)
            .await
            .map_err(|_| FileError::Broken)
    };
    let ((), answer, ()) = tokio::try_join!(send(input, header, bytes), receive(output), run)?;
    Ok(answer)
}

#[cfg(target_os = "linux")]
async fn run_worker(header: Vec<u8>, bytes: Vec<u8>) -> Result<Answer, FileError> {
    let executable = executable().ok_or(FileError::Broken)?;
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

#[cfg(target_os = "linux")]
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

#[cfg(target_os = "linux")]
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

#[cfg(target_os = "linux")]
async fn exchange(child: &mut Child, header: Vec<u8>, bytes: Vec<u8>) -> Result<Answer, FileError> {
    let input = child.stdin.take().ok_or(FileError::Broken)?;
    let output = child.stdout.take().ok_or(FileError::Broken)?;
    let (_, answer) = tokio::try_join!(send(input, header, bytes), receive(output))?;
    if !child.wait().await.map_err(|_| FileError::Broken)?.success() {
        return Err(FileError::Broken);
    }
    Ok(answer)
}

async fn send(
    mut input: impl AsyncWrite + Unpin,
    header: Vec<u8>,
    bytes: Vec<u8>,
) -> Result<(), FileError> {
    let size = u32::try_from(header.len()).map_err(|_| FileError::Broken)?;
    input.write_u32(size).await.map_err(|_| FileError::Broken)?;
    input
        .write_all(&header)
        .await
        .map_err(|_| FileError::Broken)?;
    input.write_all(&bytes).await.map_err(|_| FileError::Broken)
}

async fn receive(mut output: impl AsyncRead + Unpin) -> Result<Answer, FileError> {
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
#[cfg(target_os = "linux")]
pub fn run_statement_worker() -> ExitCode {
    use std::io::{stdin, stdout};

    let limits = [
        (Resource::As, MEMORY_BYTES),
        (Resource::Cpu, CPU_SECONDS),
        (Resource::Core, 0),
    ];
    if limit_worker(&limits)
        .and_then(|()| serve(stdin().lock(), stdout().lock()))
        .is_ok()
    {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Run one frame in the Android isolated service, after its Rust allocator was capped.
#[cfg(target_os = "android")]
pub fn run_android_statement_worker(input: File, output: File) -> bool {
    limit_worker(&[(Resource::Cpu, CPU_SECONDS), (Resource::Core, 0)])
        .and_then(|()| serve(input, output))
        .is_ok()
}

fn limit_worker(limits: &[(Resource, u64)]) -> Result<(), FileError> {
    for &(resource, maximum) in limits {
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
    Ok(())
}

fn serve(mut input: impl Read, output: impl Write) -> Result<(), FileError> {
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
    reply(output, parsed.unwrap_or_else(Answer::Invalid))
}

fn reply(mut output: impl Write, answer: Answer) -> Result<(), FileError> {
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

#[cfg(all(test, target_os = "linux"))]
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
