import { describe, expect, test } from "bun:test";
import { AlertKind, AlertService, emitPdfOpenAlert } from "@statements/pipeline/jobs/alerts";

describe("pdf open alerts", () => {
  test("strips password arguments from the stored warning", () => {
    const alerts = new AlertService();
    emitPdfOpenAlert(alerts, { bank: "icici", id: "acct" }, "/tmp/stmt.pdf", {
      message:
        "qpdf decrypt failed: Command failed: qpdf --decrypt --password=s3cret /tmp/in.pdf /tmp/out.pdf",
    });

    const warning = alerts.toStatementWarnings()[0];
    expect(warning?.kind).toBe(AlertKind.PdfOpenFailed);
    expect(warning?.message).not.toContain("s3cret");
    expect(warning?.message).toContain("--password=[REDACTED]");
  });
});
