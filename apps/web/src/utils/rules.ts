// The words and form drafts of rules. The server owns what they mean and checks them again.

import type { AccountType } from "@networthdb/contracts";
import { typeName } from "@web/utils/accounts";
import { LONG_MONTHS, longDate, WEEKDAYS } from "@web/utils/dates";
import { money, moneyField, parseMoney } from "@web/utils/money";
import { z } from "zod";

const WORDS = {
  value: "Text",
  amount: "Amount (₹)",
  min: "From (₹)",
  max: "To (₹)",
  date: "Date",
  from: "From",
  to: "To",
  weekday: "Weekday",
  month: "Month",
  accountId: "Account",
  accountType: "Account Type",
  categoryId: "Category",
  subcategoryId: "Subcategory",
  tagId: "Tag",
  tagIds: "Tags",
  importId: "Import",
  find: "Find",
  replace: "Replace With",
};

export type FieldName = keyof typeof WORDS;
export const fieldLabel = (name: FieldName) => WORDS[name];

type Test = { type: string; label: string; fields: FieldName[] };
type Subject = { label: string; tests: Test[] };

function test(type: string, label: string, ...fields: FieldName[]): Test {
  return { type, label, fields };
}

const texts = (subject: string): Test[] => [
  test(`${subject}_contains`, "Contains", "value"),
  test(`${subject}_not_contains`, "Does Not Contain", "value"),
  test(`${subject}_is`, "Is", "value"),
  test(`${subject}_is_not`, "Is Not", "value"),
  test(`${subject}_starts`, "Starts With", "value"),
  test(`${subject}_ends`, "Ends With", "value"),
  test(`${subject}_matches_regex`, "Matches Pattern", "value"),
];

const party = (side: string): Test[] => [
  test(`${side}_account_is`, "Is", "accountId"),
  test(`${side}_account_is_not`, "Is Not", "accountId"),
  test(`${side}_account_type_is`, "Type Is", "accountType"),
];

const outside = (side: string): Test[] => [
  test(`${side}_is_system`, "Is Outside Your Accounts"),
  test(`${side}_is_instrument`, "Is One of Yours"),
];

/** What a condition looks at, and how. */
export const SUBJECTS: Subject[] = [
  { label: "Description", tests: texts("description") },
  {
    label: "Reference",
    tests: [...texts("ref"), test("ref_is_empty", "Is Empty"), test("ref_is_set", "Is Set")],
  },
  {
    label: "Amount",
    tests: [
      test("amount_exactly", "Is Exactly", "amount"),
      test("amount_not", "Is Not", "amount"),
      test("amount_less", "Is Under", "amount"),
      test("amount_less_or_equal", "Is at Most", "amount"),
      test("amount_greater", "Is Over", "amount"),
      test("amount_greater_or_equal", "Is at Least", "amount"),
      test("amount_between", "Is Between", "min", "max"),
    ],
  },
  {
    label: "Date",
    tests: [
      test("date_is", "Is", "date"),
      test("date_is_not", "Is Not", "date"),
      test("date_before", "Is Before", "date"),
      test("date_after", "Is After", "date"),
      test("date_on_or_before", "Is On or Before", "date"),
      test("date_on_or_after", "Is On or After", "date"),
      test("date_between", "Is Between", "from", "to"),
      test("date_weekday_is", "Weekday Is", "weekday"),
      test("date_month_is", "Month Is", "month"),
    ],
  },
  { label: "Source", tests: [...party("source"), ...outside("source")] },
  { label: "Destination", tests: [...party("destination"), ...outside("destination")] },
  { label: "Source or Destination", tests: party("either") },
  {
    label: "Transaction",
    tests: [
      test("pair_is_spend", "Is Spend"),
      test("pair_is_income", "Is Income"),
      test("pair_is_transfer", "Is a Transfer"),
      test("has_import", "Is From a Statement"),
      test("has_no_import", "Is Not From a Statement"),
      test("import_id_is", "Is From Import", "importId"),
    ],
  },
  {
    label: "Category",
    tests: [
      test("category_is", "Is", "categoryId"),
      test("category_is_not", "Is Not", "categoryId"),
      test("subcategory_is", "Subcategory Is", "subcategoryId"),
      test("subcategory_is_not", "Subcategory Is Not", "subcategoryId"),
      test("has_category", "Is Set"),
      test("has_no_category", "Is Not Set"),
    ],
  },
  {
    label: "Tags",
    tests: [
      test("tag_is", "Include", "tagId"),
      test("tag_is_not", "Do Not Include", "tagId"),
      test("has_any_tag", "Are Set"),
      test("has_no_tags", "Are Not Set"),
    ],
  },
];

/** What a rule can do. */
export const ACTIONS: Test[] = [
  test("set_category", "Set Category", "categoryId", "subcategoryId"),
  test("clear_category", "Clear Category"),
  test("add_tag", "Add Tag", "tagId"),
  test("remove_tag", "Remove Tag", "tagId"),
  test("set_tags", "Replace Tags", "tagIds"),
  test("clear_tags", "Clear Tags"),
  test("set_destination_system", "Set Destination to System", "accountType"),
  test("set_source_system", "Set Source to System", "accountType"),
  test("set_destination_account", "Set Destination Account", "accountId"),
  test("set_source_account", "Set Source Account", "accountId"),
  test("set_description", "Set Description", "value"),
  test("prepend_description", "Add Before Description", "value"),
  test("append_description", "Add After Description", "value"),
  test("replace_in_description", "Replace in Description", "find", "replace"),
  test("set_ref_no", "Set Reference", "value"),
  test("clear_ref_no", "Clear Reference"),
  test("delete_transaction", "Delete Transaction"),
];

/** Outside accounts that money can come from or go to. */
export const SYSTEM_SIDES: Record<string, AccountType[]> = {
  set_source_system: ["unknown", "revenue", "tumbler"],
  set_destination_system: ["unknown", "expense", "tumbler"],
};

const byType = new Map(
  [...SUBJECTS.flatMap((subject) => subject.tests), ...ACTIONS].map((entry) => [entry.type, entry])
);

export const fieldsOf = (type: string): FieldName[] => byType.get(type)?.fields ?? [];
export const subjectOf = (type: string): Subject | undefined =>
  SUBJECTS.find((subject) => subject.tests.some((entry) => entry.type === type));

/** A condition or an action in a form, with every field as text. */
export type Step = { key: number; type: string; fields: Partial<Record<FieldName, string>> };
export type Group = { key: number; op: "and" | "or"; items: Node[] };
export type Node = Step | Group;

export const isGroup = (node: Node): node is Group => "items" in node;

let lastKey = 0;
export const newStep = (type: string): Step => ({ key: ++lastKey, type, fields: {} });
export const newGroup = (op: Group["op"], items: Node[]): Group => ({ key: ++lastKey, op, items });

const MONEY: FieldName[] = ["amount", "min", "max"];
const NUMBERS: FieldName[] = ["weekday", "month"];
const OPTIONAL: FieldName[] = ["subcategoryId", "replace"];

const stepSchema = z.looseObject({ type: z.string() });
const groupSchema = z.object({ op: z.enum(["and", "or"]), items: z.array(z.unknown()) });

function readField(name: FieldName, value: unknown): string {
  if (value === undefined || value === null) return "";
  if (Array.isArray(value)) return value.join(",");
  return MONEY.includes(name) ? moneyField(Number(value)) : String(value);
}

export function readStep(json: unknown): Step {
  const { type, ...rest } = stepSchema.parse(json);
  const fields = fieldsOf(type).map((name) => [name, readField(name, rest[name])]);
  return { ...newStep(type), fields: Object.fromEntries(fields) };
}

function readNode(json: unknown): Node {
  const group = groupSchema.safeParse(json);
  if (!group.success) return readStep(json);
  return newGroup(group.data.op, group.data.items.map(readNode));
}

/** A rule's condition as a group, which is what the editor shows. */
export function readCondition(json: unknown): Group {
  const node = readNode(json);
  return isGroup(node) ? node : newGroup("and", [node]);
}

type Json = z.output<ReturnType<typeof z.json>>;

/** A form that cannot be saved yet. Its message is for the person. */
export class IncompleteRule extends Error {}

function writeField(step: Step, name: FieldName): Json | undefined {
  const text = step.fields[name]?.trim() ?? "";
  if (!text) {
    // Subcategory is the point of its own conditions, and extra in the action.
    const optional = OPTIONAL.includes(name) && fieldsOf(step.type).length > 1;
    if (optional) return undefined;
    throw new IncompleteRule(`Fill in "${WORDS[name]}" of "${byType.get(step.type)?.label}".`);
  }
  if (MONEY.includes(name)) {
    const amount = parseMoney(text);
    if (amount === undefined) throw new IncompleteRule("Enter amounts as numbers.");
    return amount;
  }
  if (NUMBERS.includes(name)) return Number(text);
  return name === "tagIds" ? text.split(",") : text;
}

export function writeStep(step: Step): Json {
  const written: Record<string, Json> = { type: step.type };
  for (const name of fieldsOf(step.type)) {
    const value = writeField(step, name);
    if (value !== undefined) written[name] = value;
  }
  return written;
}

export function writeCondition(node: Node): Json {
  if (!isGroup(node)) return writeStep(node);
  if (node.items.length === 0) throw new IncompleteRule("Add a condition to every group.");
  return { op: node.op, items: node.items.map(writeCondition) };
}

type Name = (id: string) => string;

function fieldWords(step: Step, field: FieldName, name: Name): string {
  const text = step.fields[field] ?? "";
  if (!text) return "";
  if (MONEY.includes(field)) return money(parseMoney(text) ?? 0);
  switch (field) {
    case "date":
    case "from":
    case "to":
      return longDate(text);
    case "weekday":
      return WEEKDAYS[Number(text) - 1] ?? text;
    case "month":
      return LONG_MONTHS[Number(text) - 1] ?? text;
    case "accountType":
      return typeName(text as AccountType);
    case "accountId":
    case "categoryId":
    case "subcategoryId":
    case "tagId":
      return name(text);
    case "tagIds":
      return text.split(",").map(name).join(", ");
    default:
      return text;
  }
}

const valueWords = (step: Step, name: Name) =>
  fieldsOf(step.type)
    .map((field) => fieldWords(step, field, name))
    .filter(Boolean)
    .join(" and ");

const lower = (label: string) => label.charAt(0).toLowerCase() + label.slice(1);

function testWords(type: string): string {
  const label = byType.get(type)?.label.toLowerCase() ?? type;
  return `${lower(subjectOf(type)?.label ?? "")} ${label}`.trim();
}

function nodeWords(node: Node, name: Name, inner: boolean): string {
  if (!isGroup(node)) return `${testWords(node.type)} ${valueWords(node, name)}`.trim();
  const [first] = node.items;
  // `description contains SWIGGY or ZOMATO`.
  const alike = node.items.every(
    (item): item is Step => !isGroup(item) && !!first && !isGroup(first) && item.type === first.type
  );
  if (alike && first && !isGroup(first) && node.op === "or" && fieldsOf(first.type).length === 1) {
    const values = (node.items as Step[]).map((item) => valueWords(item, name));
    return `${testWords(first.type)} ${values.join(" or ")}`;
  }
  const words = node.items
    .map((item) => nodeWords(item, name, node.items.length > 1))
    .join(` ${node.op} `);
  return inner && node.items.length > 1 ? `(${words})` : words;
}

/** `Description contains SWIGGY or ZOMATO`. */
export function conditionWords(json: unknown, name: Name): string {
  const words = nodeWords(readNode(json), name, false);
  return words.charAt(0).toUpperCase() + words.slice(1);
}

function actionWord(step: Step, name: Name): string {
  const value = valueWords(step, name);
  switch (step.type) {
    case "set_category":
      // A subcategory's name has its category in it.
      return name(step.fields.subcategoryId || (step.fields.categoryId ?? ""));
    case "set_source_system":
    case "set_destination_system":
      return `Set to ${value}`;
    case "set_source_account":
      return `Set Source to ${value}`;
    case "set_destination_account":
      return `Set Destination to ${value}`;
    case "add_tag":
      return `Tag ${value}`;
    case "replace_in_description":
      return `Replace ${step.fields.find} with ${step.fields.replace || "Nothing"}`;
    default:
      return `${byType.get(step.type)?.label ?? step.type} ${value}`.trim();
  }
}

/** `Set to Expense · Food & Dining › Groceries · Tag Home`. */
export function actionWords(actions: unknown[], name: Name): string {
  return actions.map((action) => actionWord(readStep(action), name)).join(" · ");
}
