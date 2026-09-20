import type { EmailSender, Logger } from "@ndb/core";
import { createConsoleEmailSender } from "@notifications/email/console";
import { createSmtpEmailSender } from "@notifications/email/smtp";

export type EmailChannel = "console" | "smtp";

/** `starttls` refuses to send unless the connection is upgraded; `none` is for local catchers. */
export type SmtpTls = "none" | "starttls" | "implicit";

export type SmtpOptions = {
  host: string;
  port: number;
  from: string;
  tls: SmtpTls;
  auth?: { user: string; pass: string };
};

export type EmailDeliveryConfig = {
  channel: EmailChannel;
  smtp?: SmtpOptions;
};

type EmailSenderEnv = {
  email: EmailDeliveryConfig;
  logger: Logger;
};

export function createEmailSender(config: EmailSenderEnv): EmailSender {
  const { email, logger } = config;

  if (email.channel === "smtp") {
    if (!email.smtp) {
      throw new Error("notifications.config.email-smtp.required");
    }

    return createSmtpEmailSender({ ...email.smtp, logger });
  }

  return createConsoleEmailSender({ logger });
}
