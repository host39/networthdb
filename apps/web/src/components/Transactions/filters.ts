import type { TransactionQuery } from "@web/api/books";
import type { Range } from "@web/utils/period";
import { useCallback, useMemo } from "react";
import { useSearchParams } from "react-router-dom";

/** Rows of one page of a ledger. */
export const PAGE_SIZE = 100;

/** The ledger's filters live in the address, so a link or the back button brings them back. */
export type LedgerFilters = {
  word: string;
  /** `category` or `category/subcategory`. */
  category: string;
  tag: string;
  counterpart: string;
  min: string;
  max: string;
  show: string;
};

const NAMES = ["word", "category", "tag", "counterpart", "min", "max", "show"] as const;

export function readFilters(parameters: URLSearchParams): LedgerFilters {
  const read = (name: string) => parameters.get(name) ?? "";
  const subcategory = read("subcategory");
  return {
    word: read("word"),
    category: subcategory ? `${read("category")}/${subcategory}` : read("category"),
    tag: read("tag"),
    counterpart: read("counterpart"),
    min: read("min"),
    max: read("max"),
    show: read("show"),
  };
}

export function filterQuery(filters: LedgerFilters, range: Range): TransactionQuery {
  const [categoryId, subcategoryId] = filters.category.split("/");
  const amount = (text: string) => (/^\d+$/.test(text) ? Number(text) : undefined);
  return {
    ...range,
    word: filters.word.trim() || undefined,
    categoryId: subcategoryId ? undefined : categoryId || undefined,
    subcategoryId: subcategoryId || undefined,
    tagId: filters.tag || undefined,
    counterpartAccountId: filters.counterpart || undefined,
    amountMin: amount(filters.min),
    amountMax: amount(filters.max),
    uncategorizedSpend: filters.show === "uncategorized" || undefined,
  };
}

export function isFiltered(filters: LedgerFilters): boolean {
  return NAMES.some((name) => filters[name].trim() !== "");
}

/** The address with some filters changed, back on its first page. */
export function withFilters(
  current: URLSearchParams,
  { category: picked, ...patch }: Partial<LedgerFilters>
): URLSearchParams {
  const values: Record<string, string> = { ...patch, page: "" };
  if (picked !== undefined) {
    const [category = "", subcategory = ""] = picked.split("/");
    Object.assign(values, { category, subcategory });
  }
  const next = new URLSearchParams(current);
  for (const [name, value] of Object.entries(values)) {
    if (value) next.set(name, value);
    else next.delete(name);
  }
  return next;
}

export function useLedgerFilters() {
  const [parameters, setParameters] = useSearchParams();
  const filters = useMemo(() => readFilters(parameters), [parameters]);
  const page = Math.max(1, Number(parameters.get("page")) || 1);

  const change = useCallback(
    (patch: Partial<LedgerFilters>) =>
      setParameters((current) => withFilters(current, patch), { replace: true }),
    [setParameters]
  );
  const setPage = (next: number) =>
    setParameters((current) => {
      const changed = new URLSearchParams(current);
      changed.set("page", String(next));
      return changed;
    });
  return { filters, change, page, setPage };
}
