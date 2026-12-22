// The Linux and Android apps show this web app and answer every request themselves
// (`packages/device`): the page hands each one to a command of the shell (`packages/native`).

import { invoke, isTauri } from "@tauri-apps/api/core";

export function isNative(): boolean {
  return isTauri();
}

/** `fetch` for a path of the API. Its answer carries no header but the content type. */
export async function nativeFetch(
  path: string,
  init: { method: string; headers: Record<string, string>; body?: BodyInit }
): Promise<Response> {
  // Turns a form into bytes and names its boundary.
  const body = new Response(init.body);
  const type = init.headers["Content-Type"] ?? body.headers.get("Content-Type");
  const { Authorization } = init.headers;
  const answer = await invoke<ArrayBuffer>("api", await body.arrayBuffer(), {
    headers: {
      ...(Authorization ? { Authorization } : {}),
      "x-method": init.method,
      "x-path": path,
      // The shell sets its own content type on the way.
      ...(init.body !== undefined && type ? { "x-type": type } : {}),
    },
  });
  return readAnswer(answer);
}

/** Status (two bytes), length of the content type (one byte), content type, body. */
export function readAnswer(answer: ArrayBuffer): Response {
  const view = new DataView(answer);
  const status = view.getUint16(0);
  const end = 3 + view.getUint8(2);
  const type = new TextDecoder().decode(new Uint8Array(answer, 3, end - 3));
  const empty = status === 204 || status === 304;
  return new Response(empty ? null : answer.slice(end), {
    status,
    headers: type ? { "Content-Type": type } : {},
  });
}

/** Asks with the system's dialog where to save. `false` when the person closed it. */
export async function nativeSave(blob: Blob, name: string): Promise<boolean> {
  try {
    return await invoke<boolean>("save_file", await blob.arrayBuffer(), {
      headers: { "x-file-name": encodeURIComponent(name) },
    });
  } catch (error) {
    throw new Error(`${name} could not be saved: ${String(error)}`);
  }
}
