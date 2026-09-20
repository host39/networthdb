import {
  MONTHS,
  type RuleExpression,
  type RuleTextCatalogs,
  WEEKDAYS,
} from "@web/routes/rules/_parts/text/types";
import { formatIntegerAsRupee } from "@web/utils/money";

function quote(value: string): string {
  return `"${value.replace(/\\/g, "\\\\").replace(/"/g, '\\"')}"`;
}

function formatAmount(minor: number): string {
  const text = formatIntegerAsRupee(minor);
  return text.endsWith(".00") ? text.slice(0, -3) : text;
}

function nameById(rows: { id: string; name: string }[], id: string): string {
  return rows.find((row) => row.id === id)?.name ?? id;
}

function stringField(expr: RuleExpression): string {
  return typeof expr === "object" && "value" in expr && typeof expr.value === "string"
    ? expr.value
    : "";
}

const TEXT_LEAF_VERBS: Record<string, string> = {
  description_contains: "description contains",
  description_not_contains: "description does not contain",
  description_is: "description is",
  description_is_not: "description is not",
  description_starts: "description starts with",
  description_ends: "description ends with",
  description_matches_regex: "description matches",
  ref_contains: "reference contains",
  ref_not_contains: "reference does not contain",
  ref_is: "reference is",
  ref_is_not: "reference is not",
  ref_starts: "reference starts with",
  ref_ends: "reference ends with",
  ref_matches_regex: "reference matches",
};

const AMOUNT_LEAF_VERBS: Record<string, string> = {
  amount_exactly: "amount is",
  amount_not: "amount is not",
  amount_less: "amount <",
  amount_less_or_equal: "amount <=",
  amount_greater: "amount >",
  amount_greater_or_equal: "amount >=",
};

const DATE_LEAF_VERBS: Record<string, string> = {
  date_is: "date is",
  date_is_not: "date is not",
  date_before: "date before",
  date_after: "date after",
  date_on_or_before: "date on or before",
  date_on_or_after: "date on or after",
};

const ACCOUNT_NAME_VERBS: Record<string, string> = {
  source_account_is: "source account is",
  source_account_is_not: "source account is not",
  destination_account_is: "destination account is",
  destination_account_is_not: "destination account is not",
  either_account_is: "either account is",
  either_account_is_not: "either account is not",
};

const ACCOUNT_TYPE_VERBS: Record<string, string> = {
  source_account_type_is: "source type is",
  destination_account_type_is: "destination type is",
  either_account_type_is: "either type is",
};

const FIXED_LEAF_TEXT: Record<string, string> = {
  ref_is_empty: "reference is empty",
  ref_is_set: "reference is set",
  source_is_system: "source is system",
  destination_is_system: "destination is system",
  source_is_instrument: "source is instrument",
  destination_is_instrument: "destination is instrument",
  pair_is_spend: "transaction is spend",
  pair_is_income: "transaction is income",
  pair_is_transfer: "transaction is transfer",
  has_category: "category is set",
  has_no_category: "category is empty",
  has_no_tags: "has no tags",
  has_any_tag: "has any tag",
  has_import: "has import",
  has_no_import: "has no import",
};

type RuleLeaf = { type: string; [key: string]: unknown };

function isRuleLeaf(expr: RuleExpression): expr is RuleLeaf {
  return "type" in expr && typeof expr.type === "string" && !isRuleGroup(expr);
}

function formatLeaf(expr: RuleExpression, catalogs: RuleTextCatalogs): string {
  if (!isRuleLeaf(expr)) {
    return "";
  }
  return formatKnownLeaf(expr.type, expr, catalogs) ?? expr.type;
}

function formatKnownLeaf(type: string, expr: RuleLeaf, catalogs: RuleTextCatalogs): string | null {
  const fixed = FIXED_LEAF_TEXT[type];
  if (fixed) {
    return fixed;
  }
  const textVerb = TEXT_LEAF_VERBS[type];
  if (textVerb) {
    return `${textVerb} ${quote(stringField(expr))}`;
  }
  const amount = formatAmountLeaf(type, expr);
  if (amount) {
    return amount;
  }
  const date = formatDateLeaf(type, expr);
  if (date) {
    return date;
  }
  const account = formatAccountLeaf(type, expr, catalogs);
  if (account) {
    return account;
  }
  return formatTaxonomyLeaf(type, expr, catalogs);
}

function formatAmountLeaf(type: string, expr: RuleLeaf): string | null {
  if (type === "amount_between") {
    const min = typeof expr.min === "number" ? formatAmount(expr.min) : "0";
    const max = typeof expr.max === "number" ? formatAmount(expr.max) : "0";
    return `amount between ${min} and ${max}`;
  }
  const verb = AMOUNT_LEAF_VERBS[type];
  if (!verb) {
    return null;
  }
  const amount = typeof expr.amount === "number" ? formatAmount(expr.amount) : "0";
  return `${verb} ${amount}`;
}

function formatDateLeaf(type: string, expr: RuleLeaf): string | null {
  if (type === "date_between") {
    return `date between ${String(expr.from ?? "")} and ${String(expr.to ?? "")}`;
  }
  if (type === "date_weekday_is") {
    const weekday = typeof expr.weekday === "number" ? WEEKDAYS[expr.weekday - 1] : "monday";
    return `weekday is ${weekday ?? "monday"}`;
  }
  if (type === "date_month_is") {
    const month = typeof expr.month === "number" ? MONTHS[expr.month - 1] : "january";
    return `month is ${month ?? "january"}`;
  }
  const verb = DATE_LEAF_VERBS[type];
  if (!verb) {
    return null;
  }
  const date = typeof expr.date === "string" ? expr.date : "";
  return `${verb} ${date}`;
}

function formatAccountLeaf(
  type: string,
  expr: RuleLeaf,
  catalogs: RuleTextCatalogs
): string | null {
  const nameVerb = ACCOUNT_NAME_VERBS[type];
  if (nameVerb) {
    const label = nameById(
      catalogs.accounts.map((row) => ({ id: row.id, name: row.label })),
      String(expr.accountId ?? "")
    );
    return `${nameVerb} ${quote(label)}`;
  }
  const typeVerb = ACCOUNT_TYPE_VERBS[type];
  if (!typeVerb) {
    return null;
  }
  return `${typeVerb} ${String(expr.accountType ?? "")}`;
}

function formatTaxonomyLeaf(
  type: string,
  expr: RuleLeaf,
  catalogs: RuleTextCatalogs
): string | null {
  if (type === "category_is" || type === "category_is_not") {
    const name = quote(nameById(catalogs.categories, String(expr.categoryId ?? "")));
    return type === "category_is" ? `category is ${name}` : `category is not ${name}`;
  }
  if (type === "subcategory_is" || type === "subcategory_is_not") {
    return formatSubcategoryLeaf(type, expr, catalogs);
  }
  if (type === "tag_is" || type === "tag_is_not") {
    const name = quote(nameById(catalogs.tags, String(expr.tagId ?? "")));
    return type === "tag_is" ? `tag is ${name}` : `tag is not ${name}`;
  }
  if (type === "import_id_is") {
    return `import is ${quote(String(expr.importId ?? ""))}`;
  }
  return null;
}

function formatSubcategoryLeaf(type: string, expr: RuleLeaf, catalogs: RuleTextCatalogs): string {
  const child = catalogs.categories.find((row) => row.id === expr.subcategoryId);
  const parent = catalogs.categories.find((row) => row.id === child?.parentId);
  const label =
    child && parent ? `${parent.name} / ${child.name}` : String(expr.subcategoryId ?? "");
  const quoted = quote(label);
  return type === "subcategory_is" ? `category is ${quoted}` : `category is not ${quoted}`;
}

function indent(text: string): string {
  return text
    .split("\n")
    .map((line) => `  ${line}`)
    .join("\n");
}

function isRuleGroup(expr: RuleExpression): expr is { op: "and" | "or"; items: RuleExpression[] } {
  if (!("op" in expr) || !("items" in expr) || !Array.isArray(expr.items)) {
    return false;
  }
  return expr.op === "and" || expr.op === "or";
}

function formatNode(
  expr: RuleExpression,
  catalogs: RuleTextCatalogs
): { text: string; op: "and" | "or" | null; multi: boolean } {
  if (!isRuleGroup(expr)) {
    return { text: formatLeaf(expr, catalogs), op: null, multi: false };
  }
  const [only] = expr.items;
  if (expr.items.length === 1 && only) {
    return formatNode(only, catalogs);
  }
  const parts = expr.items.map((item) => {
    const child = formatNode(item, catalogs);
    if (child.multi && child.op !== expr.op) {
      return { text: `(\n${indent(child.text)}\n)` };
    }
    return { text: child.text };
  });
  return {
    text: parts.map((part) => part.text).join(`\n${expr.op} `),
    op: expr.op,
    multi: true,
  };
}

export function formatRuleWhen(when: RuleExpression, catalogs: RuleTextCatalogs): string {
  return formatNode(when, catalogs).text;
}
