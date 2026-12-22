import type { AccountType } from "@networthdb/contracts";

/** Account types a person can open, in the order the screens list them. */
export const OWN_TYPES = [
  "bank",
  "credit_card",
  "loan",
  "stocks",
  "bonds",
  "mutual_funds",
] as const satisfies readonly AccountType[];

type Name = { one: string; many: string };

const NAMES: Record<AccountType, Name> = {
  bank: { one: "Bank Account", many: "Banks" },
  credit_card: { one: "Credit Card", many: "Credit Cards" },
  loan: { one: "Loan", many: "Loans" },
  stocks: { one: "Stocks", many: "Stocks" },
  bonds: { one: "Bonds", many: "Bonds" },
  mutual_funds: { one: "Mutual Funds", many: "Mutual Funds" },
  unknown: { one: "Unknown", many: "Unknown" },
  revenue: { one: "Revenue", many: "Revenue" },
  expense: { one: "Expense", many: "Expense" },
  tumbler: { one: "Tumbler", many: "Tumbler" },
};

export const typeName = (type: AccountType) => NAMES[type].one;
export const typeGroup = (type: AccountType) => NAMES[type].many;

export function isOwn(type: AccountType): boolean {
  return (OWN_TYPES as readonly AccountType[]).includes(type);
}

/** Other types have no statements; their transactions are entered by hand. */
export function hasStatements(type: AccountType): boolean {
  return type === "bank" || type === "credit_card";
}

export function isLiability(type: AccountType): boolean {
  return type === "loan" || type === "credit_card";
}

const BANKS: Record<string, string> = {
  au: "AU Small Finance Bank",
  axis: "Axis Bank",
  bandhan: "Bandhan Bank",
  bob: "Bank of Baroda",
  canara: "Canara Bank",
  central: "Central Bank of India",
  csb: "CSB Bank",
  dbs: "DBS Bank",
  federal: "Federal Bank",
  hdfc: "HDFC Bank",
  hsbc: "HSBC",
  icici: "ICICI Bank",
  idbi: "IDBI Bank",
  idfc: "IDFC FIRST Bank",
  indian: "Indian Bank",
  indusind: "IndusInd Bank",
  iob: "Indian Overseas Bank",
  karnataka: "Karnataka Bank",
  kotak: "Kotak Mahindra Bank",
  kvb: "Karur Vysya Bank",
  onecard: "OneCard",
  pnb: "Punjab National Bank",
  rbl: "RBL Bank",
  sbi: "State Bank of India",
  sib: "South Indian Bank",
  "standard-chartered": "Standard Chartered Bank",
  uco: "UCO Bank",
  union: "Union Bank of India",
  yes: "YES Bank",
};

/** Readable names for the ids the statement readers use; other banks are named by the person. */
export function bankName(bank: string): string {
  return BANKS[bank] ?? bank;
}

const SHORT_BANKS: Record<string, string> = {
  au: "AU",
  axis: "Axis",
  bandhan: "Bandhan",
  canara: "Canara",
  central: "Central Bank",
  csb: "CSB",
  dbs: "DBS",
  federal: "Federal",
  hdfc: "HDFC",
  icici: "ICICI",
  idbi: "IDBI",
  idfc: "IDFC FIRST",
  indusind: "IndusInd",
  iob: "IOB",
  kotak: "Kotak",
  kvb: "KVB",
  pnb: "PNB",
  rbl: "RBL",
  sbi: "SBI",
  "standard-chartered": "Standard Chartered",
  uco: "UCO",
  union: "Union Bank",
  yes: "YES",
};

/**
 * How an account is called everywhere: `HDFC Regalia Gold` for the server's `hdfc (regalia-gold)`,
 * and `HDFC Credit Card` for a plain `hdfc`.
 */
export function accountName({
  label,
  accountType,
}: {
  label: string;
  accountType: AccountType;
}): string {
  const [, bank = label, variant] = /^(.+?) \((.+)\)$/.exec(label) ?? [];
  const name = SHORT_BANKS[bank] ?? bankName(bank);
  if (variant) return `${name} ${variantName(variant)}`;
  return BANKS[bank] ? `${name} ${typeName(accountType)}` : name;
}

/** `regalia_gold` as `Regalia Gold`. */
export function variantName(variant: string): string {
  return variant
    .split(/[_-]/)
    .filter(Boolean)
    .map((word) => word.charAt(0).toUpperCase() + word.slice(1))
    .join(" ");
}

export function maskedNumber(number: string): string {
  const plain = number.replace(/\s/g, "");
  return plain.length > 4 ? `····${plain.slice(-4)}` : plain;
}

/** `501000234821` as `5010 0023 4821`. */
export function spacedNumber(number: string): string {
  return /^\d+$/.test(number) ? number.replace(/(.{4})(?=.)/g, "$1 ") : number;
}
