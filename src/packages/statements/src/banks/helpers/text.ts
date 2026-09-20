const DISALLOWED = /[^A-Za-z0-9 \n\r.,/\-:()%&@#*+=<>|_$]/g;

function normalizeLine(line: string): string {
  return line.replace(/\t/g, " ").trimEnd();
}

export function sanitizeStatementText(raw: string): string {
  const cleaned = raw.replace(DISALLOWED, " ");
  return cleaned.split("\n").map(normalizeLine).join("\n");
}

export function trimByMarkers(raw: string, trimStart: string[], trimEnd: string[]): string {
  const lines = raw.split("\n");
  let startIdx = 0;

  if (trimStart.length > 0) {
    const found = lines
      .map((line, index) => ({ line, index }))
      .filter(({ line }) => trimStart.some((marker) => line.includes(marker)))
      .map(({ index }) => index);
    if (found.length > 0) {
      startIdx = Math.min(...found);
    }
  }

  let endIdx = lines.length;
  if (trimEnd.length > 0) {
    const found = lines
      .map((line, index) => ({ line, index }))
      .slice(startIdx)
      .filter(({ line }) => trimEnd.some((marker) => line.includes(marker)))
      .map(({ index }) => index);
    if (found.length === 0) {
      if (lines.some((line) => trimEnd.some((marker) => line.includes(marker)))) {
        return "";
      }
    } else {
      endIdx = Math.max(...found) + 1;
    }
  }

  if (startIdx >= endIdx) {
    return "";
  }

  return lines.slice(startIdx, endIdx).join("\n");
}

export function normalizeMatchText(text: string): string {
  return text.trim().replace(/\s+/g, " ");
}

function compactMatchText(value: string): string {
  return value.replace(/\s+/g, "");
}

function maskedCardMatches(text: string, marker: string): boolean {
  const compactMarker = compactMatchText(marker);
  if (!/^[0-9Xx]+$/.test(compactMarker) || !/[Xx]/.test(compactMarker)) {
    return false;
  }
  const last4 = compactMarker.slice(-4);
  if (!/^\d{4}$/.test(last4)) {
    return false;
  }
  return new RegExp(`X{4,}${last4}`, "i").test(compactMatchText(text));
}

const EDGE_TRANSACTIONS_HEADING = /\b(?:Rupay\s+)?Transactions\s*-\s*\d{4}\b/i;

export type StatementTextContainsAccount = {
  bank: string;
  variant?: string | null;
  accountNumber?: string;
};

const HDFC_ANNUAL_PERIOD_PATTERN = /period from\s+[A-Z]+-\d{2,4}\s+to\s+[A-Z]+-\d{2,4}/i;

export function hasEdgeTransactionsHeading(text: string): boolean {
  return EDGE_TRANSACTIONS_HEADING.test(text);
}

export function isCsbEdgeAccount(account: StatementTextContainsAccount): boolean {
  return account.bank === "csb" && account.variant === "edge";
}

export function accountNumberLastFour(accountNumber: string): string | null {
  const digits = accountNumber.replace(/\D/g, "");
  if (digits.length < 4) {
    return null;
  }
  return digits.slice(-4);
}

export function hasMaskedLastFour(text: string, last4: string): boolean {
  if (!/^\d{4}$/.test(last4)) {
    return false;
  }
  return new RegExp(`X{4,}${last4}`, "i").test(compactMatchText(text));
}

export function looksLikeHdfcAnnualStatement(text: string): boolean {
  const lowered = text.toLowerCase();
  if (
    lowered.includes("year end statement") &&
    lowered.includes("account summary for the period from")
  ) {
    return true;
  }
  if (!HDFC_ANNUAL_PERIOD_PATTERN.test(text)) {
    return false;
  }
  return lowered.includes("year end statement") || lowered.includes("account summary");
}

export function hdfcAnnualMatchesAccount(
  text: string,
  account: StatementTextContainsAccount
): boolean | null {
  if (account.bank !== "hdfc" || !looksLikeHdfcAnnualStatement(text)) {
    return null;
  }
  const last4 = accountNumberLastFour(account.accountNumber ?? "");
  if (!last4) {
    return false;
  }
  return hasMaskedLastFour(text, last4);
}

function isLastFourDigitMarker(marker: string): boolean {
  return /^\d{4}$/.test(marker.trim());
}

function csbEdgeNoActivityWaiver(
  text: string,
  marker: string,
  account?: StatementTextContainsAccount
): boolean {
  if (!account) {
    return false;
  }
  return (
    isCsbEdgeAccount(account) && isLastFourDigitMarker(marker) && !hasEdgeTransactionsHeading(text)
  );
}

function textContainsMarkerSatisfied(
  text: string,
  marker: string,
  account?: StatementTextContainsAccount
): boolean {
  if (marker.length === 0) {
    return false;
  }
  const compactText = compactMatchText(text);
  if (text.includes(marker) || compactText.includes(compactMatchText(marker))) {
    return true;
  }
  if (maskedCardMatches(text, marker)) {
    return true;
  }
  return csbEdgeNoActivityWaiver(text, marker, account);
}

export function textContainsPresent(
  text: string,
  textContains: string[],
  account?: StatementTextContainsAccount
): boolean {
  if (account && hdfcAnnualMatchesAccount(text, account) === true) {
    return true;
  }
  return textContains.some((marker) => textContainsMarkerSatisfied(text, marker, account));
}

export function textNotContainsViolated(text: string, textNotContains: string[]): boolean {
  const normalized = normalizeMatchText(text);
  return textNotContains.some(
    (marker) => marker.length > 0 && normalized.includes(normalizeMatchText(marker))
  );
}

export function statementTextEligible(
  text: string,
  textContains: string[],
  textNotContains: string[],
  isManual: boolean,
  account?: StatementTextContainsAccount
): boolean {
  if (!isManual && textNotContainsViolated(text, textNotContains)) {
    return false;
  }
  if (account) {
    const annualMatch = hdfcAnnualMatchesAccount(text, account);
    if (annualMatch === false) {
      return false;
    }
    if (annualMatch === true) {
      return true;
    }
  }
  if (
    textContains.some((marker) => marker.length > 0) &&
    !textContainsPresent(text, textContains, account)
  ) {
    return false;
  }
  return true;
}

export function purgeDropSections(text: string, dropSections: string[]): string {
  if (dropSections.length === 0) {
    return text;
  }

  let result = text;
  for (const marker of dropSections) {
    if (!marker) {
      continue;
    }
    result = result.replaceAll(marker, "");
  }

  return result
    .split("\n")
    .filter((line) => line.trim().length > 0)
    .join("\n");
}
