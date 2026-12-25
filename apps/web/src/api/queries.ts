import {
  MutationCache,
  QueryCache,
  QueryClient,
  queryOptions,
  useMutation,
  useQueryClient,
} from "@tanstack/react-query";
import * as auth from "@web/api/auth";
import * as books from "@web/api/books";
import { ApiError, describe, hasCode } from "@web/api/client";
import * as encryption from "@web/api/encryption";
import { deviceStatus } from "@web/api/server";
import { toast } from "@web/components/Ui/toasts";
import { beforeUserChange, getSession } from "@web/session";
import type { Range } from "@web/utils/period";

export const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 30_000,
      retry: (count, error) => !(error instanceof ApiError && error.status < 500) && count < 2,
    },
  },
  queryCache: new QueryCache({ onError: (error) => noticeEncryption(error) }),
  mutationCache: new MutationCache({
    onError: (error, _variables, _context, mutation) => {
      noticeEncryption(error);
      // Forms show their own failure beside the button.
      if (!mutation.meta?.quiet) toast(describe(error), "bad");
    },
  }),
});

beforeUserChange(() => queryClient.clear());

/** Encryption was turned on or locked since the page asked: its own page takes over. */
function noticeEncryption(error: unknown): void {
  if (hasCode(error, "ENCRYPTION_REQUIRED")) {
    void queryClient.invalidateQueries({ queryKey: encryptionQuery.queryKey });
  }
}

/** Where encryption stands, from the server for the web and from the device in the apps. */
export const encryptionQuery = queryOptions({
  queryKey: ["encryption"],
  queryFn: encryption.getEncryption,
  refetchInterval: (query) => (encryption.isMoving(query.state.data) ? 1000 : 30_000),
});

export const programQuery = queryOptions({
  queryKey: ["program"],
  queryFn: encryption.getProgram,
});

export const accountsQuery = queryOptions({ queryKey: ["accounts"], queryFn: books.listAccounts });
export const systemAccountsQuery = queryOptions({
  queryKey: ["accounts", "system"],
  queryFn: books.listSystemAccounts,
  staleTime: Number.POSITIVE_INFINITY,
});
export const banksQuery = queryOptions({
  queryKey: ["accounts", "banks"],
  queryFn: books.listBanks,
  staleTime: Number.POSITIVE_INFINITY,
});
export const accountQuery = (id: string) =>
  queryOptions({ queryKey: ["accounts", id], queryFn: () => books.getAccount(id) });
export const statementsQuery = (id: string) =>
  queryOptions({ queryKey: ["statements", id], queryFn: () => books.getStatements(id) });
export const pendingStatementsQuery = (id: string) =>
  queryOptions({
    queryKey: ["statements", id, "mail"],
    queryFn: () => books.pendingStatements(id),
  });
export const summaryQuery = (id: string, range: Range) =>
  queryOptions({
    queryKey: ["transactions", "summary", id, range],
    queryFn: () => books.getSummary(id, range),
  });
export const balanceQuery = (id: string, on: string) =>
  queryOptions({
    queryKey: ["transactions", "balance", id, on],
    queryFn: () => books.getBalance(id, on),
  });
export const transactionsQuery = (
  accountId: string | undefined,
  query: books.TransactionQuery,
  page: { limit: number; offset?: number }
) =>
  queryOptions({
    queryKey: ["transactions", accountId ?? "all", query, page],
    queryFn: () => books.listTransactions(accountId, query, page),
  });
export const dashboardQuery = (range: Range) =>
  queryOptions({ queryKey: ["dashboard", range], queryFn: () => books.getDashboard(range) });
export const categoriesQuery = queryOptions({
  queryKey: ["categories"],
  queryFn: books.listCategories,
});
export const tagsQuery = queryOptions({ queryKey: ["tags"], queryFn: books.listTags });
export const rulesQuery = queryOptions({ queryKey: ["rules"], queryFn: books.listRules });
export const cardsQuery = queryOptions({
  queryKey: ["cards"],
  queryFn: books.listCards,
  staleTime: Number.POSITIVE_INFINITY,
});
export const sourcesQuery = queryOptions({ queryKey: ["sources"], queryFn: books.listSources });
export const settingsQuery = queryOptions({
  queryKey: ["settings"],
  queryFn: books.getSettings,
  staleTime: Number.POSITIVE_INFINITY,
});
export const jobsQuery = queryOptions({
  queryKey: ["jobs"],
  queryFn: books.listJobs,
  refetchInterval: (query) =>
    query.state.data?.some((job) => job.status === "queued" || job.status === "running")
      ? 2000
      : 60_000,
});

export const deviceQuery = queryOptions({
  queryKey: ["device"],
  queryFn: deviceStatus,
  staleTime: Number.POSITIVE_INFINITY,
});
export const meQuery = queryOptions({ queryKey: ["me"], queryFn: auth.me });
export const setupQuery = queryOptions({
  queryKey: ["setup"],
  queryFn: auth.setupStatus,
  staleTime: Number.POSITIVE_INFINITY,
});
export const sessionsQuery = queryOptions({ queryKey: ["sessions"], queryFn: auth.listSessions });
export const tokensQuery = queryOptions({ queryKey: ["tokens"], queryFn: auth.listTokens });
export const usersQuery = queryOptions({ queryKey: ["users"], queryFn: auth.listUsers });
export const keysQuery = queryOptions({ queryKey: ["keys"], queryFn: auth.listKeys });

type WriteOptions<T, V> = {
  /** Shown once it worked. */
  done?: string | ((result: T, input: V) => string);
  after?: (result: T, input: V) => void;
  /** The form shows the failure itself. */
  quiet?: boolean;
};

/**
 * A change to the books. Balances, lists and figures depend on each other, so everything on screen
 * is read again afterwards.
 */
export function useWrite<T, V = void>(
  write: (input: V) => Promise<T>,
  { done, after, quiet }: WriteOptions<T, V> = {}
) {
  const client = useQueryClient();
  const user = getSession()?.user.id;
  return useMutation({
    mutationFn: write,
    meta: { quiet },
    onSuccess: (result, input) => {
      if (getSession()?.user.id !== user) return;
      if (done) toast(typeof done === "string" ? done : done(result, input));
      after?.(result, input);
    },
    onSettled: () => {
      if (getSession()?.user.id === user) return client.invalidateQueries();
    },
  });
}
