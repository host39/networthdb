import type { StatementWarning } from "@core/domains/account/statements/types";

type BackupJobOutput = {
  filename?: string;
  bytes?: number;
  accountsCreated?: number;
  accountsUpdated?: number;
  transactionsInserted?: number;
  transactionsSkipped?: number;
  vaultSlotsImported?: number;
  vaultSlotsSkipped?: number;
};

type RulesJobOutput = {
  matched: number;
  mutated: number;
  deleted: number;
  skipped: number;
  dryRun: boolean;
};

export type JobOutput = {
  warnings: StatementWarning[];
  backup?: BackupJobOutput;
  rules?: RulesJobOutput;
};

export const EMPTY_JOB_OUTPUT: JobOutput = { warnings: [] };

export function jobWarningOutputs(warnings: StatementWarning[]): JobOutput {
  return { warnings };
}

export function redactPasswordTokens(message: string): string {
  return message.replace(/--password=\S+/g, "--password=[REDACTED]");
}

export function redactJobOutput(output: JobOutput): { output: JobOutput; changed: boolean } {
  let changed = false;
  const warnings = (output.warnings ?? []).map((warning) => {
    const message = redactPasswordTokens(warning.message);
    if (message === warning.message) {
      return warning;
    }
    changed = true;
    return { ...warning, message };
  });
  return { output: changed ? { ...output, warnings } : output, changed };
}

export type JobLogs = string;

export class JobExecutionError extends Error {
  constructor(
    message: string,
    readonly output?: JobOutput,
    readonly logs?: JobLogs
  ) {
    super(message);
    this.name = "JobExecutionError";
  }
}
