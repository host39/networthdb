import { Worker } from "node:worker_threads";
import type { StatementPipelineResult } from "@ndb/core";
import type { StatementsEngineConfig } from "@statements/config/runtime";
import { assertQpdfAvailable } from "@statements/ingest/pdf/helpers";
import { cancelledResult } from "@statements/pipeline/jobs/result";
import type { Payload, Reply, Request, RuntimeData } from "@statements/worker/wire";

// A sync can walk a whole mailbox, so the limit is generous; it exists to free a worker that a
// hostile file has wedged, not to bound normal work.
const TASK_TIMEOUT_MS = 30 * 60 * 1000;

type Task = {
  taskId: string;
  jobId?: string;
  payload: Payload;
  onProgress?: (line: string) => void;
  resolve: (result: StatementPipelineResult) => void;
  reject: (error: Error) => void;
  timer?: ReturnType<typeof setTimeout>;
};

// A worker that dies on every start (bad import, missing native dependency) must not be
// respawned in a tight loop, or leave callers waiting on tasks that can never run.
const MAX_RESTARTS = 5;
const RESTART_DELAY_MS = 500;

type Slot = {
  worker: Worker;
  busy: boolean;
  taskId?: string;
  /** Consecutive failures; reset when a task completes. */
  restarts: number;
  dead?: boolean;
};

type StatementsPoolConfig = {
  threads: number;
  runtime: StatementsEngineConfig;
};

export class Pool {
  private readonly slots: Slot[] = [];
  private readonly queue: Task[] = [];
  private readonly active = new Map<string, Task>();
  private readonly cancelled = new Set<string>();
  private readonly ready = new Set<Worker>();
  private nextId = 0;
  private closing = false;

  private readonly runtime: RuntimeData;

  constructor(config: StatementsPoolConfig) {
    this.runtime = config.runtime;
    for (let index = 0; index < Math.max(1, config.threads); index += 1) {
      const slot: Slot = { worker: this.spawn(), busy: false, restarts: 0 };
      this.slots.push(slot);
      this.attach(slot);
    }
  }

  private spawn(): Worker {
    return new Worker(new URL("./worker.ts", import.meta.url), { workerData: this.runtime });
  }

  private attach(slot: Slot): void {
    const { worker } = slot;

    worker.on("message", (message: Reply) => {
      this.onMessage(slot, message);
    });

    // A worker that errors or exits is gone for good. Without a replacement the pool would keep
    // handing it tasks that never finish, so one bad file could remove capacity permanently.
    const replace = (error: Error) => {
      if (slot.worker !== worker) {
        return;
      }
      this.ready.delete(worker);
      if (this.closing) {
        return;
      }
      this.onFail(slot, error);

      slot.restarts += 1;
      if (slot.restarts > MAX_RESTARTS) {
        slot.dead = true;
        this.failIfNoWorkers();
        return;
      }
      setTimeout(
        () => {
          if (this.closing) {
            return;
          }
          slot.worker = this.spawn();
          this.attach(slot);
        },
        RESTART_DELAY_MS * 2 ** (slot.restarts - 1)
      );
    };

    worker.on("error", (error: unknown) => {
      replace(toError(error));
    });
    worker.on("exit", (code) => {
      replace(new Error(`statements worker exited with code ${code}`));
    });
  }

  run(
    payload: Payload,
    jobId?: string,
    onProgress?: (line: string) => void
  ): Promise<StatementPipelineResult> {
    if (this.closing) {
      return Promise.reject(new Error("statements.pool.shutting-down"));
    }
    if (this.slots.every((slot) => slot.dead)) {
      return Promise.reject(new Error("statements.pool.no-workers"));
    }

    return new Promise((resolve, reject) => {
      const taskId = `task-${this.nextId++}`;
      this.queue.push({
        taskId,
        jobId,
        payload,
        onProgress,
        resolve,
        reject,
      });
      this.dispatch();
    });
  }

  cancel(jobId: string): void {
    const pending: Task[] = [];
    for (const task of this.queue) {
      if (task.jobId === jobId) {
        task.resolve(cancelledResult());
      } else {
        pending.push(task);
      }
    }
    this.queue.splice(0, this.queue.length, ...pending);

    // Remember the cancel only while a task for this job is running here; `finish` forgets it.
    // The job runner forwards cancels for every job type, most of which never reach this pool.
    if ([...this.active.values()].some((task) => task.jobId === jobId)) {
      this.cancelled.add(jobId);
    }

    for (const slot of this.slots) {
      const task = slot.taskId !== undefined ? this.active.get(slot.taskId) : undefined;
      if (task?.jobId === jobId) {
        const request: Request = { type: "cancel", jobId };
        slot.worker.postMessage(request);
      }
    }
  }

  async shutdown(): Promise<void> {
    this.closing = true;

    for (const task of this.queue.splice(0)) {
      task.reject(new Error("statements.pool.shutting-down"));
    }

    for (const task of this.active.values()) {
      clearTimeout(task.timer);
      task.reject(new Error("statements.pool.shutting-down"));
    }
    this.active.clear();

    await Promise.all(this.slots.map(({ worker }) => worker.terminate()));
    this.slots.length = 0;
    this.ready.clear();
  }

  private dispatch(): void {
    while (this.queue.length > 0) {
      const slot = this.slots.find((entry) => !entry.busy && this.ready.has(entry.worker));
      if (!slot) {
        return;
      }

      const task = this.queue.shift();
      if (!task) {
        return;
      }

      if (task.jobId && this.cancelled.has(task.jobId)) {
        task.resolve(cancelledResult());
        continue;
      }

      slot.busy = true;
      slot.taskId = task.taskId;
      this.active.set(task.taskId, task);
      // Terminating fires "exit", which rejects the task and replaces the worker.
      task.timer = setTimeout(() => void slot.worker.terminate(), TASK_TIMEOUT_MS);

      const request: Request = {
        type: "run",
        taskId: task.taskId,
        jobId: task.jobId,
        payload: task.payload,
      };
      slot.worker.postMessage(request);
    }
  }

  private failIfNoWorkers(): void {
    if (!this.slots.every((slot) => slot.dead)) {
      return;
    }
    for (const task of this.queue.splice(0)) {
      task.reject(new Error("statements.pool.no-workers"));
    }
  }

  private onMessage(slot: Slot, message: Reply): void {
    if (message.type === "ready") {
      this.ready.add(slot.worker);
      this.dispatch();
      return;
    }

    if (message.type === "progress") {
      const task = this.active.get(message.taskId);
      task?.onProgress?.(message.line);
      return;
    }

    if (message.type === "error") {
      this.finish(slot, message.taskId, undefined, new Error(message.message));
      return;
    }

    if (message.type === "done") {
      this.finish(slot, message.taskId, message.result);
    }
  }

  private onFail(slot: Slot, error: Error): void {
    if (slot.taskId) {
      this.finish(slot, slot.taskId, undefined, error);
      return;
    }

    slot.busy = false;
    slot.taskId = undefined;
    this.dispatch();
  }

  private finish(
    slot: Slot,
    taskId: string,
    result?: StatementPipelineResult,
    error?: Error
  ): void {
    const task = this.active.get(taskId);
    this.active.delete(taskId);
    clearTimeout(task?.timer);
    if (task?.jobId) {
      this.cancelled.delete(task.jobId);
    }

    slot.busy = false;
    slot.taskId = undefined;

    if (task) {
      if (error) {
        task.reject(error);
      } else if (result) {
        slot.restarts = 0;
        task.resolve(result);
      } else {
        task.reject(new Error("statements.pool.missing-result"));
      }
    }

    this.dispatch();
  }
}

function toError(error: unknown): Error {
  return error instanceof Error ? error : new Error(String(error));
}

export function createPool(config: StatementsPoolConfig): Pool {
  assertQpdfAvailable();
  return new Pool(config);
}
