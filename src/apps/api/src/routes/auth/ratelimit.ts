import type { AuthEnv } from "@api/config/hono-env";
import { jsonBody, jsonMedia } from "@api/config/http";
import { ApiRouter, errorResponses } from "@api/config/router";
import { withRateLimit } from "@api/routes/auth/helpers";
import {
  serializeAdvancedContext,
  serializeMessage,
  serializeMfaChallenge,
  serializeSessionTokens,
  serializeWebauthnSession,
} from "@api/routes/auth/serializer";
import { isSessionTokenPair } from "@ndb/core";
import {
  API,
  advCompleteReqSchema,
  advCompleteSchema,
  advCtxSchema,
  loginReqSchema,
  loginSchema,
  messageSchema,
  pwResetBeginReqSchema,
  pwResetCompleteReqSchema,
  recoveryTokenReqSchema,
  refreshReqSchema,
  sessionTokenSchema,
  webauthnSessionSchema,
} from "@ndb/platform";

const rateLimitedRoutes = new ApiRouter<AuthEnv>();
rateLimitedRoutes.applyRouteMiddleware(withRateLimit());

rateLimitedRoutes
  .endpoint(
    {
      method: "post",
      path: API.auth.session.login,
      request: { body: jsonBody(loginReqSchema) },
      responses: {
        200: {
          content: jsonMedia(loginSchema),
          description: "Login success or multifactor challenge",
        },
        400: errorResponses[400],
        401: errorResponses[401],
        429: errorResponses[429],
      },
    },
    async (c) => {
      const { username, password } = c.req.valid("json");
      const result = await c.get("services").authService.login(username, password);

      if (isSessionTokenPair(result)) {
        return c.json(serializeSessionTokens(result), 200);
      }

      return c.json(serializeMfaChallenge(result), 200);
    }
  )
  .endpoint(
    {
      method: "post",
      path: API.auth.session.refresh,
      request: { body: jsonBody(refreshReqSchema) },
      responses: {
        200: { content: jsonMedia(sessionTokenSchema), description: "Session refreshed" },
        400: errorResponses[400],
        401: errorResponses[401],
        429: errorResponses[429],
      },
    },
    async (c) => {
      const { refreshToken } = c.req.valid("json");
      const pair = await c.get("services").authService.refresh(refreshToken);
      return c.json(serializeSessionTokens(pair), 200);
    }
  )
  .endpoint(
    {
      method: "post",
      path: API.auth.recovery.password.begin,
      request: { body: jsonBody(pwResetBeginReqSchema) },
      responses: {
        200: { content: jsonMedia(messageSchema), description: "Password reset started" },
        400: errorResponses[400],
        429: errorResponses[429],
      },
    },
    async (c) => {
      const { username, email } = c.req.valid("json");
      const result = await c.get("services").authService.recovery.beginReset(username, email);
      return c.json(serializeMessage(result.message), 200);
    }
  )
  .endpoint(
    {
      method: "post",
      path: API.auth.recovery.password.complete,
      request: { body: jsonBody(pwResetCompleteReqSchema) },
      responses: {
        204: { description: "Password reset complete" },
        400: errorResponses[400],
        429: errorResponses[429],
      },
    },
    async (c) => {
      const body = c.req.valid("json");
      await c.get("services").authService.recovery.completeReset({
        token: body.token,
        newPassword: body.newPassword,
        multifactorProof: {
          totp: body.totp,
          recoveryCode: body.recoveryCode,
          webauthnSessionId: body.webauthnSessionId,
          webauthnResponse: body.webauthnResponse,
        },
      });
      return c.body(null, 204);
    }
  )
  .endpoint(
    {
      method: "post",
      path: API.auth.recovery.password.webauthn,
      request: { body: jsonBody(recoveryTokenReqSchema) },
      responses: {
        200: {
          content: jsonMedia(webauthnSessionSchema),
          description: "WebAuthn recovery begin",
        },
        400: errorResponses[400],
        429: errorResponses[429],
      },
    },
    async (c) => {
      const { token } = c.req.valid("json");
      const result = await c.get("services").authService.recovery.beginResetWebAuthn(token);
      return c.json(serializeWebauthnSession(result.sessionId, result.options), 200);
    }
  )
  .endpoint(
    {
      method: "post",
      path: API.auth.recovery.advanced.begin,
      request: { body: jsonBody(pwResetBeginReqSchema) },
      responses: {
        200: {
          content: jsonMedia(messageSchema),
          description: "Advanced recovery started",
        },
        400: errorResponses[400],
        429: errorResponses[429],
      },
    },
    async (c) => {
      const { username, email } = c.req.valid("json");
      const result = await c.get("services").authService.recovery.beginAdvanced(username, email);
      return c.json(serializeMessage(result.message), 200);
    }
  )
  .endpoint(
    {
      method: "post",
      path: API.auth.recovery.advanced.context,
      request: { body: jsonBody(recoveryTokenReqSchema) },
      responses: {
        200: {
          content: jsonMedia(advCtxSchema),
          description: "Advanced recovery context",
        },
        400: errorResponses[400],
        429: errorResponses[429],
      },
    },
    async (c) => {
      const { token } = c.req.valid("json");
      const context = await c.get("services").authService.recovery.getContext(token);
      return c.json(serializeAdvancedContext(context), 200);
    }
  )
  .endpoint(
    {
      method: "post",
      path: API.auth.recovery.advanced.webauthn,
      request: { body: jsonBody(recoveryTokenReqSchema) },
      responses: {
        200: {
          content: jsonMedia(webauthnSessionSchema),
          description: "Advanced recovery WebAuthn",
        },
        400: errorResponses[400],
        429: errorResponses[429],
      },
    },
    async (c) => {
      const { token } = c.req.valid("json");
      const result = await c.get("services").authService.recovery.beginAdvancedWebAuthn(token);
      return c.json(serializeWebauthnSession(result.sessionId, result.options), 200);
    }
  )
  .endpoint(
    {
      method: "post",
      path: API.auth.recovery.advanced.complete,
      request: { body: jsonBody(advCompleteReqSchema) },
      responses: {
        200: {
          content: jsonMedia(advCompleteSchema),
          description: "Advanced recovery MFA enrollment required",
        },
        204: { description: "Advanced recovery complete" },
        400: errorResponses[400],
        429: errorResponses[429],
      },
    },
    async (c) => {
      const body = c.req.valid("json");
      const enrollment = await c.get("services").authService.recovery.completeAdvanced({
        token: body.token,
        newPassword: body.newPassword,
        phraseVerifier: body.phraseVerifier,
        webauthnSessionId: body.webauthnSessionId,
        webauthnResponse: body.webauthnResponse,
      });

      if (enrollment) {
        return c.json(serializeMfaChallenge(enrollment), 200);
      }

      return c.body(null, 204);
    }
  );

export default rateLimitedRoutes;
