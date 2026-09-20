import { isSystemAccountType, type SystemAccountType } from "@core/domains/account/constants";
import { JobExecutionError } from "@core/domains/jobs/embedded/output";

type BackupCategoryRow = {
  id: string;
  parent_id: string | null;
  name: string;
  created_at: string;
  updated_at: string;
};

type BackupTagRow = {
  id: string;
  name: string;
  created_at: string;
  updated_at: string;
};

type BackupRuleGroupRow = {
  id: string;
  sort_order: number;
  active: boolean;
  title: string;
  description: string | null;
  created_at: string;
  updated_at: string;
};

type BackupRuleRow = {
  id: string;
  group_id: string;
  sort_order: number;
  active: boolean;
  stop_processing: boolean;
  run_on_create: boolean;
  title: string;
  description: string | null;
  when: unknown;
  actions: unknown;
  created_at: string;
  updated_at: string;
};

type FieldType = "string" | "number" | "boolean" | "string?";

function hasFields(row: unknown, fields: Record<string, FieldType>): boolean {
  if (typeof row !== "object" || row === null) {
    return false;
  }
  const entry = row as Record<string, unknown>;
  return Object.entries(fields).every(([name, type]) =>
    type === "string?"
      ? entry[name] === null || typeof entry[name] === "string"
      : typeof entry[name] === type
  );
}

// The archive is user-supplied, so every row is checked before anything trusts its shape.
function parseRows<T>(
  raw: string | undefined,
  label: string,
  fields: Record<string, FieldType>
): T[] {
  if (!raw) {
    return [];
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    throw new JobExecutionError(`${label} file is invalid.`);
  }
  if (!Array.isArray(parsed) || !parsed.every((row) => hasFields(row, fields))) {
    throw new JobExecutionError(`${label} file is invalid.`);
  }
  return parsed as T[];
}

const TIMESTAMPS = { created_at: "string", updated_at: "string" } as const;

export function parseRuleGroupRows(raw: string | undefined): BackupRuleGroupRow[] {
  return parseRows(raw, "Rule groups", {
    id: "string",
    sort_order: "number",
    active: "boolean",
    title: "string",
    description: "string?",
    ...TIMESTAMPS,
  });
}

export function parseRuleRows(raw: string | undefined): BackupRuleRow[] {
  return parseRows(raw, "Rules", {
    id: "string",
    group_id: "string",
    sort_order: "number",
    active: "boolean",
    stop_processing: "boolean",
    run_on_create: "boolean",
    title: "string",
    description: "string?",
    ...TIMESTAMPS,
  });
}

export type BackupImportRow = {
  id: string;
  account_id: string;
  created_at: string;
};

export function parseSystemAccounts(
  raw: string
): Array<{ id: string; account_type: SystemAccountType; label: string }> {
  const parsed = JSON.parse(raw) as unknown;
  if (!Array.isArray(parsed)) {
    throw new JobExecutionError("System accounts file is invalid.");
  }
  return parsed.map((row) => {
    if (typeof row !== "object" || row === null) {
      throw new JobExecutionError("System accounts file has an invalid entry.");
    }
    const entry = row as Record<string, unknown>;
    const id = typeof entry.id === "string" ? entry.id : "";
    const accountType = entry.account_type;
    const label = typeof entry.label === "string" ? entry.label : "";
    if (!id || typeof accountType !== "string" || !isSystemAccountType(accountType)) {
      throw new JobExecutionError("System accounts file has an invalid entry.");
    }
    return { id, account_type: accountType, label };
  });
}

export function parseCategoryRows(raw: string | undefined): BackupCategoryRow[] {
  return parseRows(raw, "Categories", {
    id: "string",
    parent_id: "string?",
    name: "string",
    ...TIMESTAMPS,
  });
}

export function parseTagRows(raw: string | undefined): BackupTagRow[] {
  return parseRows(raw, "Tags", { id: "string", name: "string", ...TIMESTAMPS });
}

export function parseImportRow(raw: unknown): BackupImportRow {
  if (typeof raw !== "object" || raw === null) {
    throw new JobExecutionError("Imports file has an invalid entry.");
  }
  const entry = raw as Record<string, unknown>;
  const id = typeof entry.id === "string" ? entry.id : "";
  const accountId = typeof entry.account_id === "string" ? entry.account_id : "";
  const createdAt = typeof entry.created_at === "string" ? entry.created_at : "";
  if (!id || !accountId || !createdAt) {
    throw new JobExecutionError("Imports file has an invalid entry.");
  }
  return { id, account_id: accountId, created_at: createdAt };
}

export function sortCategoriesForImport(rows: BackupCategoryRow[]): BackupCategoryRow[] {
  const byId = new Map(rows.map((row) => [row.id, row]));
  // Walks up at most once per row, so a parent cycle in a crafted archive cannot recurse forever.
  const depth = (row: BackupCategoryRow): number => {
    let level = 0;
    let parent = row.parent_id ? byId.get(row.parent_id) : undefined;
    while (parent) {
      level += 1;
      if (level > rows.length) {
        throw new JobExecutionError("Categories file has a parent cycle.");
      }
      parent = parent.parent_id ? byId.get(parent.parent_id) : undefined;
    }
    return row.parent_id ? Math.max(level, 1) : 0;
  };
  return [...rows].sort((a, b) => depth(a) - depth(b));
}
