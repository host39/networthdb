import { describe, expect, test } from "bun:test";
import {
  jobWarningOutputs,
  redactJobOutput,
  redactPasswordTokens,
} from "@core/domains/jobs/embedded/output";

describe("jobWarningOutputs", () => {
  test("returns empty warnings for empty input", () => {
    expect(jobWarningOutputs([])).toEqual({ warnings: [] });
  });

  test("returns structured output for warnings", () => {
    const output = jobWarningOutputs([
      {
        kind: "parse.warning",
        message: "Something happened",
        account: "acct-1",
        sourceFile: "statement.pdf",
        textContains: ["balance"],
      },
    ]);

    expect(output).toEqual({
      warnings: [
        {
          kind: "parse.warning",
          message: "Something happened",
          account: "acct-1",
          sourceFile: "statement.pdf",
          textContains: ["balance"],
        },
      ],
    });
  });
});

describe("redactPasswordTokens", () => {
  test("strips qpdf password flags from stored messages", () => {
    const secret = "statement-secret";
    const message = `Command failed: qpdf --decrypt --password=${secret} in.pdf out.pdf`;
    const redacted = redactPasswordTokens(message);
    expect(redacted).toContain("--password=[REDACTED]");
    expect(redacted).not.toContain(secret);
    expect(redactPasswordTokens("no secret here")).toBe("no secret here");
  });

  test("redacts warning messages inside job output", () => {
    const secret = "statement-secret";
    const { output, changed } = redactJobOutput({
      warnings: [
        {
          kind: "pdf_open_failed",
          message: `qpdf --password=${secret} failed`,
          account: "acct-1",
          sourceFile: "statement.pdf",
          textContains: [],
        },
      ],
    });
    expect(changed).toBe(true);
    expect(output.warnings[0]?.message).not.toContain(secret);
  });
});
