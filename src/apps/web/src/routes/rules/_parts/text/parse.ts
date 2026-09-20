import { ACCOUNT_TYPES } from "@ndb/platform";
import { type Tok, tokenize, type Word } from "@web/routes/rules/_parts/text/tokenize";
import {
  fail,
  MONTHS,
  type RuleExpression,
  type RuleTextCatalogs,
  RuleTextError,
  WEEKDAYS,
} from "@web/routes/rules/_parts/text/types";
import { parseRupeeToInteger } from "@web/utils/money";

const MAX_LEAVES = 20;

const MAX_DEPTH = 4;

function rupees(raw: string, line: number): number {
  let minor: number;
  try {
    minor = parseRupeeToInteger(raw);
  } catch {
    fail(line, "Amount must be greater than 0.");
  }
  if (!Number.isInteger(minor) || minor <= 0) {
    fail(line, "Amount must be greater than 0.");
  }
  return minor;
}

function sameName(left: string, right: string): boolean {
  return left.trim().toLowerCase() === right.trim().toLowerCase();
}

function uniqueId(
  rows: { id: string; name: string }[],
  name: string,
  kind: "account" | "category" | "tag",
  line: number
): string {
  const matches = rows.filter((row) => sameName(row.name, name));
  if (matches.length === 0) {
    const label = kind === "account" ? "account" : kind === "category" ? "category" : "tag";
    fail(line, `Unknown ${label} "${name}".`);
  }
  if (matches.length > 1) {
    fail(line, `More than one ${kind} is named "${name}".`);
  }
  return matches[0]?.id ?? "";
}

function namedAccountLeaf(side: "source" | "destination" | "either", negated: boolean): string {
  if (side === "source") {
    return negated ? "source_account_is_not" : "source_account_is";
  }
  if (side === "destination") {
    return negated ? "destination_account_is_not" : "destination_account_is";
  }
  return negated ? "either_account_is_not" : "either_account_is";
}

function accountTypeLeaf(side: "source" | "destination" | "either"): string {
  if (side === "source") {
    return "source_account_type_is";
  }
  if (side === "destination") {
    return "destination_account_type_is";
  }
  return "either_account_type_is";
}

class Parser {
  private index = 0;
  private leaves = 0;
  private depth = 0;

  constructor(
    private readonly tokens: Tok[],
    private readonly catalogs: RuleTextCatalogs
  ) {}

  parse(): RuleExpression {
    if (this.peek().kind === "eof") {
      throw new RuleTextError("Write at least one condition.");
    }
    const expr = this.parseOr();
    if (this.peek().kind !== "eof") {
      const tok = this.peek();
      fail(tok.line, "Unexpected text after the conditions.");
    }
    return expr;
  }

  private peek(): Tok {
    return this.tokens[this.index] ?? { kind: "eof", line: 1 };
  }

  private take(): Tok {
    const tok = this.peek();
    if (tok.kind !== "eof") {
      this.index += 1;
    }
    return tok;
  }

  private wordIs(value: string): boolean {
    const tok = this.peek();
    return tok.kind === "word" && tok.value.toLowerCase() === value;
  }

  private takeWord(expected?: string): Word {
    const tok = this.peek();
    if (tok.kind !== "word") {
      fail(tok.line, "Expected a word.");
    }
    if (expected && tok.value.toLowerCase() !== expected) {
      fail(tok.line, `Expected ${expected}.`);
    }
    this.take();
    return tok;
  }

  private takeString(): string {
    const tok = this.peek();
    if (tok.kind !== "string") {
      fail(tok.line, "Expected a quoted value.");
    }
    this.take();
    return tok.value;
  }

  private takeNumber(): { raw: string; line: number } {
    const tok = this.peek();
    if (tok.kind !== "number") {
      fail(tok.line, "Expected a number.");
    }
    this.take();
    return { raw: tok.value, line: tok.line };
  }

  private takeDate(): string {
    const tok = this.takeWord();
    if (!/^\d{4}-\d{2}-\d{2}$/.test(tok.value)) {
      fail(tok.line, "Expected a date as YYYY-MM-DD.");
    }
    return tok.value;
  }

  private leaf(type: string, extra?: Record<string, unknown>): RuleExpression {
    this.leaves += 1;
    if (this.leaves > MAX_LEAVES) {
      throw new RuleTextError("This rule has more than 20 conditions.");
    }
    return extra ? { type, ...extra } : { type };
  }

  private parseOr(): RuleExpression {
    const items = [this.parseAnd()];
    while (this.wordIs("or")) {
      this.take();
      items.push(this.parseAnd());
    }
    return items.length === 1 ? (items[0] as RuleExpression) : { op: "or", items };
  }

  private parseAnd(): RuleExpression {
    const items = [this.parsePrimary()];
    while (this.wordIs("and")) {
      this.take();
      items.push(this.parsePrimary());
    }
    return items.length === 1 ? (items[0] as RuleExpression) : { op: "and", items };
  }

  private parsePrimary(): RuleExpression {
    if (this.peek().kind === "lparen") {
      const open = this.take();
      this.depth += 1;
      if (this.depth > MAX_DEPTH) {
        fail(open.line, "Groups can only nest 4 levels deep.");
      }
      if (this.peek().kind === "rparen") {
        fail(open.line, "A group needs at least one condition.");
      }
      const inner = this.parseOr();
      if (this.peek().kind !== "rparen") {
        fail(this.peek().line, "Expected ).");
      }
      this.take();
      this.depth -= 1;
      return inner;
    }
    return this.parseCondition();
  }

  private parseCondition(): RuleExpression {
    const first = this.peek();
    if (first.kind !== "word") {
      fail(first.line, "Expected a condition.");
    }
    const head = first.value.toLowerCase();
    return (
      this.parseValueCondition(head) ??
      this.parseWhenCondition(head) ??
      this.parsePartyCondition(head, first.line) ??
      fail(first.line, "Unknown condition.")
    );
  }

  private parseValueCondition(head: string): RuleExpression | null {
    if (head === "description" || head === "reference") {
      this.take();
      return this.parseTextField(head === "description" ? "description" : "reference");
    }
    if (head === "amount") {
      this.take();
      return this.parseAmount();
    }
    if (head === "date") {
      this.take();
      return this.parseDate();
    }
    return null;
  }

  private parseWhenCondition(head: string): RuleExpression | null {
    if (head === "weekday") {
      return this.parseNamedIndex(
        "date_weekday_is",
        "weekday",
        WEEKDAYS,
        "Expected a weekday name."
      );
    }
    if (head === "month") {
      return this.parseNamedIndex("date_month_is", "month", MONTHS, "Expected a month name.");
    }
    return null;
  }

  private parseNamedIndex(
    type: string,
    field: "weekday" | "month",
    names: readonly string[],
    message: string
  ): RuleExpression {
    this.take();
    this.takeWord("is");
    const name = this.takeWord();
    const index = names.indexOf(name.value.toLowerCase());
    if (index < 0) {
      fail(name.line, message);
    }
    return this.leaf(type, { [field]: index + 1 });
  }

  private parsePartyCondition(head: string, line: number): RuleExpression | null {
    if (head === "source" || head === "destination" || head === "either") {
      return this.parseAccountSide(head);
    }
    if (head === "transaction") {
      return this.parseTransactionKind();
    }
    if (head === "category") {
      return this.parseCategory();
    }
    if (head === "tag") {
      return this.parseTag(line);
    }
    if (head === "has") {
      return this.parseHas();
    }
    if (head === "import") {
      return this.parseImport(line);
    }
    return null;
  }

  private parseTransactionKind(): RuleExpression {
    this.take();
    this.takeWord("is");
    const kind = this.takeWord();
    const map: Record<string, string> = {
      spend: "pair_is_spend",
      income: "pair_is_income",
      transfer: "pair_is_transfer",
    };
    const type = map[kind.value.toLowerCase()];
    if (!type) {
      fail(kind.line, "Expected spend, income, or transfer.");
    }
    return this.leaf(type);
  }

  private parseTag(line: number): RuleExpression {
    this.take();
    if (this.wordIs("is") && this.lookaheadIsNot()) {
      this.takeWord("is");
      this.takeWord("not");
      return this.leaf("tag_is_not", { tagId: this.resolveTag(this.takeString(), line) });
    }
    this.takeWord("is");
    return this.leaf("tag_is", { tagId: this.resolveTag(this.takeString(), line) });
  }

  private parseHas(): RuleExpression {
    this.take();
    if (this.wordIs("no")) {
      return this.parseHasNo();
    }
    if (this.wordIs("any")) {
      this.take();
      this.takeWord("tag");
      return this.leaf("has_any_tag");
    }
    if (this.wordIs("import")) {
      this.take();
      return this.leaf("has_import");
    }
    fail(this.peek().line, "Expected no tags, any tag, import, or no import.");
  }

  private parseHasNo(): RuleExpression {
    this.take();
    if (this.wordIs("tags")) {
      this.take();
      return this.leaf("has_no_tags");
    }
    if (this.wordIs("import")) {
      this.take();
      return this.leaf("has_no_import");
    }
    fail(this.peek().line, "Expected tags or import.");
  }

  private parseImport(line: number): RuleExpression {
    this.take();
    this.takeWord("is");
    const id = this.takeString();
    if (!/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(id)) {
      fail(line, "Expected an import id.");
    }
    return this.leaf("import_id_is", { importId: id });
  }

  private lookaheadIsNot(): boolean {
    const first = this.tokens[this.index];
    const second = this.tokens[this.index + 1];
    return (
      first?.kind === "word" &&
      first.value.toLowerCase() === "is" &&
      second?.kind === "word" &&
      second.value.toLowerCase() === "not"
    );
  }

  private parseTextField(field: "description" | "reference"): RuleExpression {
    const prefix = field === "description" ? "description" : "ref";
    if (this.wordIs("contains")) {
      this.take();
      return this.leaf(`${prefix}_contains`, { value: this.takeString() });
    }
    if (this.wordIs("does")) {
      this.take();
      this.takeWord("not");
      this.takeWord("contain");
      return this.leaf(`${prefix}_not_contains`, { value: this.takeString() });
    }
    if (this.wordIs("starts")) {
      this.take();
      this.takeWord("with");
      return this.leaf(`${prefix}_starts`, { value: this.takeString() });
    }
    if (this.wordIs("ends")) {
      this.take();
      this.takeWord("with");
      return this.leaf(`${prefix}_ends`, { value: this.takeString() });
    }
    if (this.wordIs("matches")) {
      this.take();
      return this.leaf(`${prefix}_matches_regex`, { value: this.takeString() });
    }
    if (this.wordIs("is")) {
      this.take();
      if (field === "reference" && this.wordIs("empty")) {
        this.take();
        return this.leaf("ref_is_empty");
      }
      if (field === "reference" && this.wordIs("set")) {
        this.take();
        return this.leaf("ref_is_set");
      }
      if (this.wordIs("not")) {
        this.take();
        return this.leaf(`${prefix}_is_not`, { value: this.takeString() });
      }
      return this.leaf(`${prefix}_is`, { value: this.takeString() });
    }
    fail(this.peek().line, "Expected a comparison.");
  }

  private parseAmount(): RuleExpression {
    if (this.wordIs("is")) {
      this.take();
      if (this.wordIs("not")) {
        this.take();
        const num = this.takeNumber();
        return this.leaf("amount_not", { amount: rupees(num.raw, num.line) });
      }
      const num = this.takeNumber();
      return this.leaf("amount_exactly", { amount: rupees(num.raw, num.line) });
    }
    if (this.wordIs("between")) {
      this.take();
      const min = this.takeNumber();
      this.takeWord("and");
      const max = this.takeNumber();
      const minMinor = rupees(min.raw, min.line);
      const maxMinor = rupees(max.raw, max.line);
      if (minMinor > maxMinor) {
        fail(min.line, "Minimum is greater than maximum.");
      }
      return this.leaf("amount_between", { min: minMinor, max: maxMinor });
    }
    const op = this.peek();
    if (op.kind !== "op") {
      fail(op.line, "Expected an amount comparison.");
    }
    this.take();
    const num = this.takeNumber();
    const amount = rupees(num.raw, num.line);
    const type =
      op.value === "<"
        ? "amount_less"
        : op.value === "<="
          ? "amount_less_or_equal"
          : op.value === ">"
            ? "amount_greater"
            : "amount_greater_or_equal";
    return this.leaf(type, { amount });
  }

  private parseDate(): RuleExpression {
    if (this.wordIs("between")) {
      this.take();
      const from = this.takeDate();
      this.takeWord("and");
      const to = this.takeDate();
      if (from > to) {
        fail(this.peek().line, "Minimum is greater than maximum.");
      }
      return this.leaf("date_between", { from, to });
    }
    if (this.wordIs("is")) {
      this.take();
      if (this.wordIs("not")) {
        this.take();
        return this.leaf("date_is_not", { date: this.takeDate() });
      }
      return this.leaf("date_is", { date: this.takeDate() });
    }
    if (this.wordIs("before")) {
      this.take();
      return this.leaf("date_before", { date: this.takeDate() });
    }
    if (this.wordIs("after")) {
      this.take();
      return this.leaf("date_after", { date: this.takeDate() });
    }
    if (this.wordIs("on")) {
      this.take();
      this.takeWord("or");
      if (this.wordIs("before")) {
        this.take();
        return this.leaf("date_on_or_before", { date: this.takeDate() });
      }
      this.takeWord("after");
      return this.leaf("date_on_or_after", { date: this.takeDate() });
    }
    fail(this.peek().line, "Expected a date comparison.");
  }

  private parseAccountSide(side: "source" | "destination" | "either"): RuleExpression {
    const start = this.take();
    if (this.wordIs("account")) {
      return this.parseNamedAccount(side, start.line);
    }
    if (this.wordIs("type")) {
      return this.parseAccountType(side);
    }
    if (side !== "either" && this.wordIs("is")) {
      return this.parseSystemOrInstrument(side);
    }
    fail(start.line, "Expected an account condition.");
  }

  private parseNamedAccount(
    side: "source" | "destination" | "either",
    line: number
  ): RuleExpression {
    this.take();
    const negated = this.lookaheadIsNot();
    this.takeWord("is");
    if (negated) {
      this.takeWord("not");
    }
    const name = this.takeString();
    const accountId = uniqueId(
      this.catalogs.accounts.map((row) => ({ id: row.id, name: row.label })),
      name,
      "account",
      line
    );
    return this.leaf(namedAccountLeaf(side, negated), { accountId });
  }

  private parseAccountType(side: "source" | "destination" | "either"): RuleExpression {
    this.take();
    this.takeWord("is");
    const name = this.takeWord();
    const accountType = name.value.toLowerCase();
    if (!(ACCOUNT_TYPES as readonly string[]).includes(accountType)) {
      fail(name.line, "Unknown account type.");
    }
    return this.leaf(accountTypeLeaf(side), { accountType });
  }

  private parseSystemOrInstrument(side: "source" | "destination"): RuleExpression {
    this.take();
    if (this.wordIs("system")) {
      this.take();
      return this.leaf(side === "source" ? "source_is_system" : "destination_is_system");
    }
    this.takeWord("instrument");
    return this.leaf(side === "source" ? "source_is_instrument" : "destination_is_instrument");
  }

  private parseCategory(): RuleExpression {
    const start = this.take();
    this.takeWord("is");
    if (this.wordIs("empty")) {
      this.take();
      return this.leaf("has_no_category");
    }
    if (this.wordIs("set")) {
      this.take();
      return this.leaf("has_category");
    }
    const negated = this.wordIs("not");
    if (negated) {
      this.take();
    }
    const name = this.takeString();
    const slash = name.indexOf(" / ");
    if (slash === -1) {
      const roots = this.catalogs.categories.filter((row) => row.parentId === null);
      const categoryId = uniqueId(roots, name, "category", start.line);
      return this.leaf(negated ? "category_is_not" : "category_is", { categoryId });
    }
    const parentName = name.slice(0, slash);
    const childName = name.slice(slash + 3);
    const parentId = uniqueId(
      this.catalogs.categories.filter((row) => row.parentId === null),
      parentName,
      "category",
      start.line
    );
    const subcategoryId = uniqueId(
      this.catalogs.categories.filter((row) => row.parentId === parentId),
      childName,
      "category",
      start.line
    );
    return this.leaf(negated ? "subcategory_is_not" : "subcategory_is", { subcategoryId });
  }

  private resolveTag(name: string, line: number): string {
    return uniqueId(this.catalogs.tags, name, "tag", line);
  }
}

export function parseRuleText(
  text: string,
  catalogs: RuleTextCatalogs
): { ok: true; when: RuleExpression } | { ok: false; error: string } {
  try {
    const when = new Parser(tokenize(text), catalogs).parse();
    return { ok: true, when };
  } catch (error: unknown) {
    if (error instanceof RuleTextError) {
      return { ok: false, error: error.message };
    }
    return { ok: false, error: "Could not read conditions." };
  }
}
