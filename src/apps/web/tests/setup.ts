import { GlobalRegistrator } from "@happy-dom/global-registrator";

// Bun's own networking and crypto stay in place: happy-dom's copies enforce browser rules (CORS,
// same-origin) that only get in the way of tests that stub `fetch`.
const native = {
  fetch: globalThis.fetch,
  Request: globalThis.Request,
  Response: globalThis.Response,
  Headers: globalThis.Headers,
  FormData: globalThis.FormData,
  AbortController: globalThis.AbortController,
  AbortSignal: globalThis.AbortSignal,
  Blob: globalThis.Blob,
  File: globalThis.File,
  URL: globalThis.URL,
  URLSearchParams: globalThis.URLSearchParams,
  BroadcastChannel: globalThis.BroadcastChannel,
};

GlobalRegistrator.register({ url: "http://localhost:3000" });
Object.assign(globalThis, native);

export function resetSessionStorage(): void {
  sessionStorage.clear();
}
