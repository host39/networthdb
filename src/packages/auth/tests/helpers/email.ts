import type { EmailSender, SendEmailRequest } from "@core/ports/email";

export class CapturingEmailSender implements EmailSender {
  readonly messages: SendEmailRequest[] = [];

  async sendEmail(request: SendEmailRequest): Promise<void> {
    this.messages.push(request);
  }

  clearMessages(): void {
    this.messages.length = 0;
  }
}

/** The recovery token from an email: in the link when one is configured, else on its own line. */
export function parseEmailToken(body: string): string {
  const lines = body.split("\n");
  const fromLink = /#token=([^\s]+)/.exec(body)?.[1];
  const pasteIndex = lines.indexOf("Paste this token on the recovery page:");
  const token = fromLink ?? (pasteIndex >= 0 ? lines[pasteIndex + 1] : undefined);
  if (!token) {
    throw new Error("token not found in email body");
  }

  return token;
}
