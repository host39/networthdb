import { type BootstrapEnv, envPort, envUrl, getEnv } from "@bootstrap/config/env";
import type { AppEnv } from "@ndb/core";
import type { EmailChannel, EmailDeliveryConfig, SmtpTls } from "@notifications/config";
import { z } from "zod";

const emailChannelSchema = z.enum(["console", "smtp"]);
const smtpTlsSchema = z.enum(["none", "starttls", "implicit"]);

export type RecoveryConfig = {
  recoveryAppBaseUrl: string | null;
  ttl: {
    password: number;
    advanced: number;
  };
  email: EmailDeliveryConfig;
};

function parseEmailChannel(rawChannel: string): EmailChannel {
  const result = emailChannelSchema.safeParse(rawChannel);
  if (!result.success) {
    throw new Error(`bootstrap.config.env.invalid-email-channel.value.${rawChannel}`);
  }

  return result.data;
}

function loadSmtpTls(env: BootstrapEnv, environment: AppEnv): SmtpTls {
  const tls = smtpTlsSchema.safeParse(
    env.SMTP_TLS ?? (environment === "production" ? "starttls" : "none")
  );
  if (!tls.success) {
    throw new Error(`bootstrap.config.env.invalid-smtp-tls.value.${env.SMTP_TLS}`);
  }
  if (environment === "production" && tls.data === "none") {
    throw new Error("bootstrap.config.env.production-forbidden.smtp-tls-none");
  }

  return tls.data;
}

export function loadRecoveryConfig(env: BootstrapEnv, environment: AppEnv): RecoveryConfig {
  const channel = parseEmailChannel(
    env.EMAIL_CHANNEL ?? (environment === "local" ? "console" : "smtp")
  );
  // The console channel writes recovery links to the log.
  if (environment === "production" && channel === "console") {
    throw new Error("bootstrap.config.env.production-forbidden.email-channel-console");
  }

  const email: EmailDeliveryConfig =
    channel === "smtp"
      ? {
          channel: "smtp",
          smtp: {
            host: getEnv(env, "SMTP_HOST", z.string(), "required"),
            port: getEnv(env, "SMTP_PORT", envPort, "required"),
            from: getEnv(env, "SMTP_FROM", z.string(), "required"),
            tls: loadSmtpTls(env, environment),
            auth:
              env.SMTP_USERNAME && env.SMTP_PASSWORD
                ? { user: env.SMTP_USERNAME, pass: env.SMTP_PASSWORD }
                : undefined,
          },
        }
      : { channel: "console" };

  return {
    recoveryAppBaseUrl: getEnv(env, "RECOVERY_APP_BASE_URL", envUrl, "optional"),
    ttl: {
      password: env.RECOVERY_PASSWORD_TOKEN_TTL,
      advanced: env.RECOVERY_ADVANCED_TOKEN_TTL,
    },
    email,
  };
}
