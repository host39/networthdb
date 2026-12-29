import { ApiError, describe, hasCode } from "@web/api/client";
import { toast } from "@web/components/Ui/toasts";
import { getSessionGeneration, useSessionGeneration } from "@web/session";
import {
  type Context,
  createContext,
  type PropsWithChildren,
  useCallback,
  useContext,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";

const FRESH_FOR = 30_000;
const ENCRYPTION = "encryption";

type ActiveRead = {
  key: string;
  refreshOnWrite: boolean;
  reload: (clear?: boolean) => Promise<void>;
};

/** Coordinates mounted reads for one session; each hook owns its response and request lifetime. */
class FetchScope {
  #reads = new Set<ActiveRead>();
  #resetListeners = new Set<() => void>();
  revision = 0;

  constructor(private readonly generation: number) {}

  current(revision: number): boolean {
    return this.revision === revision && getSessionGeneration() === this.generation;
  }

  getRevision = (): number => this.revision;

  subscribe = (listener: () => void): (() => void) => {
    this.#resetListeners.add(listener);
    return () => this.#resetListeners.delete(listener);
  };

  register(read: ActiveRead): () => void {
    this.#reads.add(read);
    return () => this.#reads.delete(read);
  }

  async refresh(key?: string): Promise<void> {
    if (!this.current(this.revision)) return;
    const reads = [...this.#reads].filter((read) =>
      key === undefined ? read.refreshOnWrite : read.key === key
    );
    await Promise.all(reads.map((read) => read.reload()));
  }

  async reset(): Promise<void> {
    if (!this.current(this.revision)) return;
    this.revision += 1;
    for (const listener of this.#resetListeners) listener();
    await Promise.all([...this.#reads].map((read) => read.reload(true)));
  }

  notice(error: unknown, source?: string): void {
    if (source !== ENCRYPTION && hasCode(error, "ENCRYPTION_REQUIRED")) {
      void this.refresh(ENCRYPTION);
    }
  }
}

const FetchContext = createContext<FetchScope | null>(null);

export function FetchProvider({ children }: PropsWithChildren) {
  const generation = useSessionGeneration();
  const scope = useMemo(() => new FetchScope(generation), [generation]);
  return <FetchContext.Provider value={scope}>{children}</FetchContext.Provider>;
}

export function useFetchScope(): FetchScope {
  const scope = useContext(FetchContext);
  if (!scope) throw new Error("Fetch hooks require a FetchProvider.");
  return scope;
}

export function useSharedRead<T>(resource: Context<T | null>): T {
  const value = useContext(resource);
  if (value === null) throw new Error("Mount the provider for this shared read.");
  return value;
}

type ReadOptions<T> = {
  key: string;
  load: (signal: AbortSignal) => Promise<T>;
  enabled?: boolean;
  staleTime?: number;
  poll?: (data: T | undefined) => number;
  placeholderGroup?: string;
  retry?: boolean;
  refreshOnWrite?: boolean;
};

type ReadState<T> = {
  scope: FetchScope;
  revision: number;
  key: string;
  placeholderGroup?: string;
  data?: T;
  error?: unknown;
  finishedAt?: number;
  fetching: boolean;
};

export type ReadResult<T> = {
  data: T | undefined;
  error: unknown;
  isPending: boolean;
  isFetching: boolean;
  isPlaceholderData: boolean;
  refetch: () => Promise<void>;
  refetchIfStale: () => Promise<void>;
  setData: (data: T) => void;
};

function readRequest() {
  let finish!: (replacement?: Promise<void>) => void;
  const done = new Promise<void>((resolve) => {
    finish = (replacement) => resolve(replacement);
  });
  return { controller: new AbortController(), done, finish };
}

function pause(ms: number, signal: AbortSignal): Promise<void> {
  return new Promise((resolve, reject) => {
    signal.throwIfAborted();
    const timer = window.setTimeout(() => {
      signal.removeEventListener("abort", abort);
      resolve();
    }, ms);
    function abort() {
      window.clearTimeout(timer);
      reject(signal.reason);
    }
    signal.addEventListener("abort", abort, { once: true });
  });
}

async function loadRead<T>(
  load: ReadOptions<T>["load"],
  signal: AbortSignal,
  retry: boolean
): Promise<T> {
  // Let React discard a Strict Mode effect before it starts a request.
  await Promise.resolve();
  for (let attempts = 0; ; attempts += 1) {
    signal.throwIfAborted();
    try {
      return await load(signal);
    } catch (error) {
      signal.throwIfAborted();
      if (!retry || attempts === 2 || (error instanceof ApiError && error.status < 500)) {
        throw error;
      }
      await pause(1000 * 2 ** attempts, signal);
    }
  }
}

/** Read one resource. Changing the key abandons the old request and its response. */
export function useRead<T>(options: ReadOptions<T>): ReadResult<T> {
  const { key, placeholderGroup, enabled = true, refreshOnWrite = true } = options;
  const scope = useFetchScope();
  const revision = useSyncExternalStore(scope.subscribe, scope.getRevision);
  const [state, setState] = useState<ReadState<T>>();
  const latest = useRef(options);
  const previous = useRef<ReadState<T>>(undefined);
  const actions = useRef<{
    scope: FetchScope;
    key: string;
    reload: () => Promise<void>;
    revalidate: () => Promise<void>;
    setData: (data: T) => void;
  }>(undefined);
  useLayoutEffect(() => {
    latest.current = options;
  });

  useLayoutEffect(() => {
    if (!enabled) return;
    let active = true;
    let timer: number | undefined;
    let request: ReturnType<typeof readRequest> | undefined;
    const canPoll = () => document.visibilityState !== "hidden" && navigator.onLine;
    const cancel = (replacement?: Promise<void>) => {
      // Even when the native request cannot be interrupted, callers await its replacement.
      request?.finish(replacement);
      request?.controller.abort();
      request = undefined;
    };
    const clearTimer = () => {
      window.clearTimeout(timer);
      timer = undefined;
    };
    const publish = (patch: Partial<ReadState<T>>) => {
      const next: ReadState<T> = {
        scope,
        key,
        placeholderGroup,
        revision: scope.revision,
        fetching: false,
        ...patch,
      };
      previous.current = next;
      setState(next);
    };
    const schedule = () => {
      clearTimer();
      const interval = latest.current.poll?.(previous.current?.data);
      if (interval !== undefined && interval > 0 && Number.isFinite(interval) && canPoll()) {
        timer = window.setTimeout(() => {
          timer = undefined;
          if (canPoll()) void reload();
        }, interval);
      }
    };
    const pending = (clear: boolean) => {
      const retained = clear ? undefined : previous.current;
      if (retained?.scope !== scope || retained.revision !== scope.revision) {
        publish({ fetching: true });
      } else if (retained.key === key) {
        publish({ data: retained.data, finishedAt: retained.finishedAt, fetching: true });
      } else if (!placeholderGroup || retained.placeholderGroup !== placeholderGroup) {
        publish({ fetching: true });
      }
    };
    const failed = (error: unknown) => {
      const retained = previous.current;
      publish({ data: retained?.key === key ? retained.data : undefined, error });
      scope.notice(error, key);
    };
    const settle = async (reading: ReturnType<typeof readRequest>, revision: number) => {
      const { signal } = reading.controller;
      const current = () => active && !signal.aborted && scope.current(revision);
      try {
        const { load, retry = true } = latest.current;
        const data = await loadRead(load, signal, retry);
        if (current()) publish({ data, finishedAt: Date.now() });
      } catch (error) {
        if (current()) failed(error);
      } finally {
        reading.finish();
        if (current()) {
          request = undefined;
          schedule();
        }
      }
    };
    const reload = async (clear = false) => {
      const revision = scope.revision;
      if (!scope.current(revision)) return;
      clearTimer();
      const next = readRequest();
      cancel(next.done);
      request = next;
      pending(clear);
      void settle(next, revision);
      await next.done;
    };
    const isStale = () => {
      const finishedAt = previous.current?.finishedAt;
      return (
        finishedAt === undefined ||
        Date.now() - finishedAt >= (latest.current.staleTime ?? FRESH_FOR)
      );
    };
    const revalidate = async () => {
      if (request) await request.done;
      else if (isStale()) await reload();
    };
    const wake = () => {
      if (!canPoll() || request) return;
      if (isStale()) {
        void reload();
      } else if (timer === undefined) {
        schedule();
      }
    };
    const unregister = scope.register({ key, refreshOnWrite, reload });
    actions.current = {
      scope,
      key,
      reload,
      revalidate,
      setData: (data) => {
        if (!scope.current(scope.revision)) return;
        cancel();
        publish({ data, finishedAt: Date.now() });
        schedule();
      },
    };
    if (
      previous.current?.key === key &&
      previous.current.scope === scope &&
      previous.current.revision === scope.revision
    ) {
      wake();
    } else {
      void reload();
    }
    document.addEventListener("visibilitychange", wake);
    window.addEventListener("focus", wake);
    window.addEventListener("online", wake);
    return () => {
      active = false;
      actions.current = undefined;
      cancel();
      clearTimer();
      unregister();
      document.removeEventListener("visibilitychange", wake);
      window.removeEventListener("focus", wake);
      window.removeEventListener("online", wake);
    };
  }, [enabled, key, placeholderGroup, refreshOnWrite, scope]);

  const refetch = useCallback(async () => {
    const read = actions.current;
    if (read?.scope === scope && read.key === key) await read.reload();
  }, [key, scope]);
  const refetchIfStale = useCallback(async () => {
    const read = actions.current;
    if (read?.scope === scope && read.key === key) await read.revalidate();
  }, [key, scope]);
  const setData = useCallback(
    (data: T) => {
      const read = actions.current;
      if (read?.scope === scope && read.key === key) read.setData(data);
    },
    [key, scope]
  );
  const current = state?.scope === scope && state.revision === revision ? state : undefined;
  const matching = current?.key === key ? current : undefined;
  const isPlaceholderData = Boolean(
    enabled &&
      !matching &&
      placeholderGroup &&
      current?.placeholderGroup === placeholderGroup &&
      current.data !== undefined
  );
  const data = isPlaceholderData ? current?.data : matching?.data;
  const error = matching?.error ?? null;
  return {
    data,
    error,
    isPending: data === undefined && error === null,
    isFetching: enabled && (matching?.fetching ?? true),
    isPlaceholderData,
    refetch,
    refetchIfStale,
    setData,
  };
}

type WriteOptions<T, V> = {
  done?: string | ((result: T, input: V) => string);
  after?: (result: T, input: V) => void | Promise<void>;
  onError?: (error: unknown, input: V) => void | Promise<void>;
  quiet?: boolean;
  refresh?: boolean;
};

type WriteState<T> = {
  scope: FetchScope;
  revision: number;
  data?: T;
  error?: unknown;
  isPending: boolean;
};

export function useFetchWrite<T, V = void>(
  write: (input: V) => Promise<T>,
  { done, after, onError, quiet, refresh = true }: WriteOptions<T, V> = {}
) {
  const scope = useFetchScope();
  const revision = useSyncExternalStore(scope.subscribe, scope.getRevision);
  const [state, setState] = useState<WriteState<T>>();
  const attempt = useRef(0);
  const reset = () => {
    attempt.current += 1;
    setState(undefined);
  };
  const mutateAsync = async (input: V): Promise<T> => {
    const id = ++attempt.current;
    const current = () => scope.current(revision);
    const publish = (next: Omit<WriteState<T>, "scope" | "revision">) => {
      if (current() && id === attempt.current) setState({ scope, revision, ...next });
    };
    const success = async (result: T) => {
      if (!current()) return;
      if (done) toast(typeof done === "string" ? done : done(result, input));
      await after?.(result, input);
    };
    const failure = async (error: unknown) => {
      if (!current()) return;
      scope.notice(error);
      if (!quiet) toast(describe(error), "bad");
      await onError?.(error, input);
    };
    if (!current()) throw new DOMException("The session changed.", "AbortError");
    publish({ isPending: true });
    let next: Omit<WriteState<T>, "scope" | "revision"> = { isPending: false };
    try {
      const result = await write(input);
      await success(result);
      next = { ...next, data: result };
      return result;
    } catch (error) {
      next = { ...next, error };
      await failure(error);
      throw error;
    } finally {
      if (refresh && current()) await scope.refresh();
      publish(next);
    }
  };
  const current = state?.scope === scope && state.revision === revision ? state : undefined;
  return {
    mutate: (input: V) => void mutateAsync(input).catch(() => {}),
    mutateAsync,
    reset,
    data: current?.data,
    error: current?.error ?? null,
    isPending: current?.isPending ?? false,
  };
}
