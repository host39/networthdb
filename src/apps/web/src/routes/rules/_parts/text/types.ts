export type RuleExpression =
  | { op: "and"; items: RuleExpression[] }
  | { op: "or"; items: RuleExpression[] }
  | { type: string; [key: string]: unknown };

export type RuleTextCatalogs = {
  accounts: { id: string; label: string }[];
  categories: { id: string; name: string; parentId: string | null }[];
  tags: { id: string; name: string }[];
};

export const WEEKDAYS = [
  "monday",
  "tuesday",
  "wednesday",
  "thursday",
  "friday",
  "saturday",
  "sunday",
];

export const MONTHS = [
  "january",
  "february",
  "march",
  "april",
  "may",
  "june",
  "july",
  "august",
  "september",
  "october",
  "november",
  "december",
];

export class RuleTextError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "RuleTextError";
  }
}

export function fail(line: number, message: string): never {
  throw new RuleTextError(`Line ${line}: ${message}`);
}
