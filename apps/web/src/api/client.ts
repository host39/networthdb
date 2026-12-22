import { errorResponseSchema, REQUEST_ID_HEADER } from "@networthdb/contracts";
import { API_URL } from "@web/config";
import { log } from "@web/logging";

type ResponseSchema<T> = {
  parse: (body: unknown) => T;
};

export class ApiError extends Error {
  constructor(
    message: string,
    readonly status: number,
    readonly code?: string,
    readonly requestId?: string
  ) {
    super(message);
    this.name = "ApiError";
  }
}

async function readError(response: Response): Promise<ApiError> {
  const requestId = response.headers.get(REQUEST_ID_HEADER) ?? undefined;
  const parsed = errorResponseSchema.safeParse(await response.json().catch(() => undefined));
  const message = parsed.success
    ? parsed.data.error
    : `Request failed with status ${response.status}`;
  return new ApiError(message, response.status, parsed.data?.code, requestId);
}

export async function apiFetch<T>(path: string, schema: ResponseSchema<T>): Promise<T> {
  const response = await fetch(`${API_URL}${path}`, {
    headers: { [REQUEST_ID_HEADER]: crypto.randomUUID() },
  });

  if (!response.ok) {
    const error = await readError(response);
    log("warn", "web.api.request.failed", {
      path,
      status: error.status,
      code: error.code,
      requestId: error.requestId,
    });
    throw error;
  }

  return schema.parse(await response.json());
}
