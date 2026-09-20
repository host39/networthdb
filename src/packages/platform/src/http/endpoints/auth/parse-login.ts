import { loginDataSchema } from "@platform/http/endpoints/auth/session";
import type { SessionTokenApi } from "@platform/http/endpoints/types";

export type TokenPair = SessionTokenApi;

export type LoginResult =
  | { kind: "authenticated"; tokens: TokenPair }
  | {
      kind: "multifactor_required";
      multifactorToken: string;
      expiresIn: number;
      methods: string[];
    }
  | {
      kind: "multifactor_enrollment_required";
      multifactorToken: string;
      expiresIn: number;
      methods: string[];
    };

const UNEXPECTED_LOGIN = "Unexpected login response from auth service.";

/** Reads the `data` of a login response: either a token pair or a multifactor challenge. */
export function parseLoginResponse(payload: unknown): LoginResult {
  const parsed = loginDataSchema.safeParse(payload);
  if (!parsed.success) {
    throw new Error(UNEXPECTED_LOGIN);
  }
  const data = parsed.data;

  if ("sessionToken" in data) {
    return {
      kind: "authenticated",
      tokens: {
        sessionToken: data.sessionToken,
        refreshToken: data.refreshToken,
        expiresIn: data.expiresIn,
      },
    };
  }

  if (data.status === "multifactor_required") {
    return {
      kind: "multifactor_required",
      multifactorToken: data.multifactorToken,
      expiresIn: data.expiresIn,
      methods: data.methods,
    };
  }

  if (data.status === "multifactor_enrollment_required") {
    return {
      kind: "multifactor_enrollment_required",
      multifactorToken: data.multifactorToken,
      expiresIn: data.expiresIn,
      methods: data.methods,
    };
  }

  throw new Error(UNEXPECTED_LOGIN);
}
