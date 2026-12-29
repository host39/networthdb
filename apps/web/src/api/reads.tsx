import * as auth from "@web/api/auth";
import * as books from "@web/api/books";
import { getEncryption, isMoving } from "@web/api/encryption";
import { type ReadResult, useRead, useSharedRead } from "@web/api/fetch-hooks";
import { deviceStatus } from "@web/api/server";
import { isNative } from "@web/native";
import { createContext, type ReactNode, useCallback, useContext, useEffect, useState } from "react";

const DeviceContext = createContext<ReadResult<Awaited<ReturnType<typeof deviceStatus>>> | null>(
  null
);

export function DeviceReadProvider({ children }: { children: ReactNode }) {
  const device = useRead({
    key: "device",
    load: deviceStatus,
    enabled: isNative(),
    staleTime: Number.POSITIVE_INFINITY,
  });
  return <DeviceContext.Provider value={device}>{children}</DeviceContext.Provider>;
}

export function useDevice() {
  return useFreshOnMount(useSharedRead(DeviceContext));
}

function useAccountReads() {
  const encryption = useRead({
    key: "encryption",
    load: getEncryption,
    poll: (data) => (isMoving(data) ? 1000 : 30_000),
  });
  const me = useRead({ key: "me", load: auth.me });
  return { encryption, me };
}

const AccountContext = createContext<ReturnType<typeof useAccountReads> | null>(null);

export function AccountReadProvider({ children }: { children: ReactNode }) {
  const value = useAccountReads();
  return <AccountContext.Provider value={value}>{children}</AccountContext.Provider>;
}

function useAccountData() {
  const value = useContext(AccountContext);
  if (!value) throw new Error("AccountReadProvider is missing.");
  return value;
}

export function useEncryption() {
  return useFreshOnMount(useAccountData().encryption);
}

export function useMe() {
  return useFreshOnMount(useAccountData().me);
}

type Catalog = "banks" | "cards" | "categories" | "tags" | "rules";

function useBookReads() {
  const [requested, setRequested] = useState<Partial<Record<Catalog, true>>>({});
  const requestCatalog = useCallback((catalog: Catalog) => {
    setRequested((current) => (current[catalog] ? current : { ...current, [catalog]: true }));
  }, []);
  const accounts = useRead({ key: "accounts", load: books.listAccounts });
  const systemAccounts = useRead({
    key: "accounts:system",
    load: books.listSystemAccounts,
    staleTime: Number.POSITIVE_INFINITY,
  });
  const banks = useRead({
    key: "accounts:banks",
    load: books.listBanks,
    enabled: requested.banks === true,
    staleTime: Number.POSITIVE_INFINITY,
  });
  const cards = useRead({
    key: "cards",
    load: books.listCards,
    enabled: requested.cards === true,
    staleTime: Number.POSITIVE_INFINITY,
  });
  const categories = useRead({
    key: "categories",
    load: books.listCategories,
    enabled: requested.categories === true,
  });
  const tags = useRead({ key: "tags", load: books.listTags, enabled: requested.tags === true });
  const rules = useRead({ key: "rules", load: books.listRules, enabled: requested.rules === true });
  const jobs = useRead({
    key: "jobs",
    load: books.listJobs,
    poll: (data) =>
      data?.some((job) => job.status === "queued" || job.status === "running") ? 2000 : 60_000,
  });
  const settings = useRead({
    key: "settings",
    load: books.getSettings,
    staleTime: Number.POSITIVE_INFINITY,
  });
  return {
    accounts,
    systemAccounts,
    banks,
    cards,
    categories,
    tags,
    rules,
    jobs,
    settings,
    requestCatalog,
  };
}

const BooksContext = createContext<ReturnType<typeof useBookReads> | null>(null);

export function BookReadProvider({ children }: { children: ReactNode }) {
  const value = useBookReads();
  return <BooksContext.Provider value={value}>{children}</BooksContext.Provider>;
}

function useBookData() {
  const value = useContext(BooksContext);
  if (!value) throw new Error("BookReadProvider is missing.");
  return value;
}

export function useAccounts() {
  return useFreshOnMount(useBookData().accounts);
}

export function useSystemAccounts() {
  return useFreshOnMount(useBookData().systemAccounts);
}

function useFreshOnMount<T extends Pick<ReadResult<unknown>, "refetchIfStale">>(
  read: T,
  enabled = true
): T {
  const { refetchIfStale } = read;
  useEffect(() => {
    if (enabled) void refetchIfStale();
  }, [refetchIfStale, enabled]);
  return read;
}

function useCatalog<K extends Catalog>(
  catalog: K,
  enabled = true
): ReturnType<typeof useBookReads>[K] {
  const data = useBookData();
  const { requestCatalog } = data;
  useEffect(() => {
    if (enabled) requestCatalog(catalog);
  }, [requestCatalog, catalog, enabled]);
  return useFreshOnMount(data[catalog], enabled);
}

export function useBanks() {
  return useCatalog("banks");
}

export function useCards(enabled = true) {
  return useCatalog("cards", enabled);
}

export function useCategories() {
  return useCatalog("categories");
}

export function useTags() {
  return useCatalog("tags");
}

export function useRules(enabled = true) {
  return useCatalog("rules", enabled);
}

export function useJobs() {
  return useFreshOnMount(useBookData().jobs);
}

export function useSettingsRead() {
  return useFreshOnMount(useBookData().settings);
}
