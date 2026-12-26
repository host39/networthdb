//! The Android activity passes pipe descriptors to a short-lived service.

use std::alloc::System;
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI64, Ordering};

use jni::objects::{Global, JObject};
use jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jint};
use jni::{Env, EnvUnowned, JValue, JavaVM, jni_sig, jni_str};
use networthdb_statements::{
    AndroidStatementWorkerFuture, enable_android_statement_worker, run_android_statement_worker,
};
use tokio::sync::Semaphore;

const WORKER_MEMORY: usize = 384 * 1024 * 1024;
static BRIDGE: OnceLock<Bridge> = OnceLock::new();
static WORKER: Semaphore = Semaphore::const_new(1);
static NEXT_ID: AtomicI64 = AtomicI64::new(1);

#[global_allocator]
static ALLOCATOR: cap::Cap<System> = cap::Cap::new(System, usize::MAX);

struct Bridge {
    vm: JavaVM,
    receiver: Global<JObject<'static>>,
}

/// Called once from the activity; the isolated service does not install a client transport.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_host39_networthdb_StatementWorkerBridge_installNative<'caller>(
    mut env: EnvUnowned<'caller>,
    receiver: JObject<'caller>,
) {
    let _ = env
        .with_env(|env| -> jni::errors::Result<()> {
            let vm = env.get_java_vm()?;
            let receiver = env.new_global_ref(receiver)?;
            let _ = BRIDGE.set(Bridge { vm, receiver });
            enable_android_statement_worker(exchange);
            Ok(())
        })
        .into_outcome();
}

/// Only the isolated service calls this method, with two independently detached descriptors.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_host39_networthdb_StatementWorkerService_runNative(
    _env: EnvUnowned<'_>,
    _receiver: JObject<'_>,
    input: jint,
    output: jint,
) -> jboolean {
    if input < 0 || output < 0 || input == output {
        return JNI_FALSE;
    }
    // SAFETY: ParcelFileDescriptor.detachFd gives this call ownership of each open descriptor.
    let (input, output) = unsafe { (File::from_raw_fd(input), File::from_raw_fd(output)) };
    if ALLOCATOR.set_limit(WORKER_MEMORY).is_ok() && run_android_statement_worker(input, output) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

struct Cancel {
    bridge: &'static Bridge,
    id: i64,
    done: bool,
}

impl Drop for Cancel {
    fn drop(&mut self) {
        if !self.done {
            let (bridge, id) = (self.bridge, self.id);
            tauri::async_runtime::spawn_blocking(move || {
                let _ = bridge.vm.attach_current_thread_for_scope(|env| {
                    let result = env.call_method(
                        &bridge.receiver,
                        jni_str!("cancel"),
                        jni_sig!((long) -> void),
                        &[JValue::Long(id)],
                    );
                    clear_exception(env);
                    result.map(|_| ())
                });
            });
        }
    }
}

fn exchange(input: OwnedFd, output: OwnedFd) -> AndroidStatementWorkerFuture {
    Box::pin(async move {
        let bridge = BRIDGE
            .get()
            .ok_or_else(|| io::Error::other("statement worker unavailable"))?;
        let slot = WORKER.acquire().await.map_err(io::Error::other)?;
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let mut cancel = Cancel {
            bridge,
            id,
            done: false,
        };
        let worker = tauri::async_runtime::spawn_blocking(move || {
            let _slot = slot;
            bridge.parse(id, input, output)
        });
        let result = worker.await.map_err(io::Error::other);
        cancel.done = result.is_ok();
        result?
    })
}

impl Bridge {
    fn parse(&self, id: i64, input: OwnedFd, output: OwnedFd) -> io::Result<()> {
        let answered = self
            .vm
            .attach_current_thread_for_scope(|env| {
                let result = env.call_method(
                    &self.receiver,
                    jni_str!("parse"),
                    jni_sig!((long, int, int) -> boolean),
                    &[
                        JValue::Long(id),
                        JValue::Int(input.as_raw_fd()),
                        JValue::Int(output.as_raw_fd()),
                    ],
                );
                clear_exception(env);
                result.and_then(|value| value.z())
            })
            .map_err(io::Error::other)?;
        if !answered {
            return Err(io::Error::other("statement worker did not answer"));
        }
        Ok(())
    }
}

fn clear_exception(env: &Env<'_>) {
    // Keep exception messages and stacks on the Java side of the bridge.
    if env.exception_check() {
        env.exception_clear();
    }
}
