import { type ErrorResponse, errorResponseSchema, REQUEST_ID_HEADER } from "@networthdb/contracts";
import { API_URL } from "@web/config";
import { log } from "@web/logging";
import { isNative, nativeFetch, nativeSave } from "@web/native";
import { getSession, getSessionGeneration, setSession } from "@web/session";
import type { z } from "zod";

export class ApiError extends Error {
  constructor(
    message: string,
    readonly status: number,
    readonly code?: string,
    readonly field?: string,
    readonly details?: ErrorResponse["details"]
  ) {
    super(message);
    this.name = "ApiError";
  }
}

export function hasCode(error: unknown, code: string): boolean {
  return error instanceof ApiError && error.code === code;
}

/** What a form or a page shows for a failure. */
export function describe(error: unknown): string {
  if (error instanceof ApiError) {
    const wait = error.details?.retryAfterSecs;
    if (typeof wait !== "number") return error.message;
    return `${error.message} Try again in ${wait < 90 ? `${wait} seconds` : `${Math.ceil(wait / 60)} minutes`}.`;
  }
  if (error instanceof TypeError) return "The server cannot be reached.";
  return error instanceof Error ? error.message : "Something went wrong.";
}

export type Query = Record<string, string | number | boolean | undefined>;

type Options = {
  method?: "GET" | "POST" | "PUT" | "PATCH" | "DELETE";
  query?: Query;
  body?: unknown;
  form?: FormData;
  signal?: AbortSignal;
  /** For calls outside the current session. */
  token?: string;
};

function search(query: Query = {}): string {
  const parameters = new URLSearchParams();
  for (const [name, value] of Object.entries(query)) {
    if (value !== undefined && value !== "") parameters.set(name, String(value));
  }
  const text = parameters.toString();
  return text ? `?${text}` : "";
}

async function failure(path: string, response: Response): Promise<ApiError> {
  const parsed = errorResponseSchema.safeParse(await response.json().catch(() => undefined));
  const body = parsed.data;
  log("warn", "web.api.request.failed", {
    path,
    status: response.status,
    code: body?.code,
    requestId: response.headers.get(REQUEST_ID_HEADER) ?? undefined,
  });
  const message = body?.error ?? `The request failed with status ${response.status}.`;
  return new ApiError(message, response.status, body?.code, body?.field, body?.details);
}

export async function send(path: string, options: Options = {}): Promise<Response> {
  const { signal } = options;
  signal?.throwIfAborted();
  const generation = getSessionGeneration();
  const token = options.token ?? getSession()?.token;
  const headers: Record<string, string> = {};
  if (token) headers.Authorization = `Bearer ${token}`;
  if (options.body !== undefined) headers["Content-Type"] = "application/json";
  const target = `${path}${search(options.query)}`;
  const init = {
    method: options.method ?? "GET",
    headers,
    body: options.form ?? (options.body === undefined ? undefined : JSON.stringify(options.body)),
  };
  const response = await (isNative()
    ? nativeFetch(target, init)
    : fetch(`${API_URL}${target}`, { ...init, signal }));
  // The native bridge may still return after the caller abandons a read.
  signal?.throwIfAborted();
  if (response.ok) return response;
  const error = await failure(path, response);
  signal?.throwIfAborted();
  // The session ended: back to the sign-in page.
  if (
    error.status === 401 &&
    error.code === "UNAUTHORIZED" &&
    generation === getSessionGeneration() &&
    token === getSession()?.token
  ) {
    setSession(null);
  }
  throw error;
}

export async function request<T extends z.ZodType>(
  schema: T,
  path: string,
  options?: Options
): Promise<z.output<T>> {
  const response = await send(path, options);
  return schema.parse(await response.json());
}

/** Saves a file the server answers with. `false` when the person changed their mind. */
export async function saveFile(blob: Blob, name: string): Promise<boolean> {
  if (isNative()) return nativeSave(blob, name);
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
  return true;
}
