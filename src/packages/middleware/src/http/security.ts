import { API } from "@ndb/platform";
import { bodyLimit } from "hono/body-limit";
import { createMiddleware } from "hono/factory";

const DEFAULT_MAX_BODY_BYTES = 64 * 1024;
const MULTIPART_MAX_BODY_BYTES = 32 * 1024 * 1024;
// These routes accept up to 5,000 transactions in one request, which the default cannot hold.
const BULK_MAX_BODY_BYTES = 4 * 1024 * 1024;
const BULK_PATH = /\/transactions\/(?:batch|bulk|bulk-delete)$/;

type SecurityOptions = {
  backupMaxUploadBytes?: number;
};

function maxBodyBytes(
  contentType: string | undefined,
  path: string,
  backupMaxUploadBytes: number
): number {
  if (!contentType?.includes("multipart/form-data")) {
    return BULK_PATH.test(path) ? BULK_MAX_BODY_BYTES : DEFAULT_MAX_BODY_BYTES;
  }
  return path === API.backup.import ? backupMaxUploadBytes : MULTIPART_MAX_BODY_BYTES;
}

export function security(options: SecurityOptions = {}) {
  const backupMaxUploadBytes = options.backupMaxUploadBytes ?? 512 * 1024 * 1024;

  return createMiddleware(async (c, next) => {
    c.header("X-Content-Type-Options", "nosniff");
    c.header("Referrer-Policy", "no-referrer");
    c.header("X-Frame-Options", "DENY");

    // `bodyLimit` counts bytes as they arrive, so a chunked upload with no Content-Length cannot
    // slip past the limit.
    const limit = bodyLimit({
      maxSize: maxBodyBytes(c.req.header("Content-Type"), c.req.path, backupMaxUploadBytes),
      onError: (context) =>
        context.json({ error: "Request body is too large.", code: "PAYLOAD_TOO_LARGE" }, 413),
    });
    return limit(c, next);
  });
}
