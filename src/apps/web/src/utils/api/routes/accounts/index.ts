import {
  API,
  accountDetailsSchema,
  accountListSchema,
  accountSchema,
  apiPath,
  bankListSchema,
  jobCreatedSchema,
} from "@ndb/platform";
import { formToAccountBody } from "@web/utils/accounts";
import { apiBlob, apiRequest } from "@web/utils/api/client";
import {
  createVersionedResource,
  VAULT_LOCKED_MESSAGE,
  withVaultDek,
} from "@web/utils/api/helpers";
import {
  invalidateAllAccountCaches,
  registerAccountCacheHandlers,
} from "@web/utils/api/routes/accounts/cache";
import type {
  Account,
  AccountApi,
  AccountDetails,
  AccountDetailsApi,
  AccountDetailsParams,
  AccountFileParams,
  AccountListQuery,
  AccountListResponse,
  AccountType,
  AccountUpdatePayload,
  AccountWritePayload,
  BankListResponse,
  StatementUploadParams,
} from "@web/utils/api/routes/accounts/types";
import { authedRequest, fetchMe, withSessionToken } from "@web/utils/api/routes/auth";
import type { JobCreatedResponse } from "@web/utils/api/routes/jobs/types";
import { fetchBalanceAsOf } from "@web/utils/api/routes/transactions";
import { ApiError } from "@web/utils/api/types";
import { isE2eeEnabled, parseClientSettings } from "@web/utils/crypto/client-settings";
import { readDEK } from "@web/utils/crypto/session";
import { openField } from "@web/utils/crypto/vault";
import { errorMessage } from "@web/utils/errors";
import { normalizeAccountDateInput } from "@web/utils/time";
import { useEffect, useRef } from "react";

const detailsCache = new Map<string, Promise<AccountDetails>>();
const balanceCache = new Map<string, Promise<{ on: string; balance: number }>>();
let banksCache: Promise<BankListResponse> | null = null;

async function openAccount(dek: CryptoKey | null, account: AccountApi): Promise<Account> {
  let accountNumber: string;
  if (dek) {
    try {
      accountNumber = await openField(dek, account.accountNumber);
    } catch (error) {
      throw new Error(
        `Failed to decrypt account ${account.id} (${account.bank}): ${errorMessage(error, "decryption failed")}`
      );
    }
  } else {
    accountNumber = account.accountNumber;
  }
  return {
    ...account,
    accountNumber,
    currentBalance:
      "currentBalance" in account && typeof account.currentBalance === "number"
        ? account.currentBalance
        : 0,
  };
}

async function openAccountDetails(
  dek: CryptoKey | null,
  details: AccountDetailsApi
): Promise<AccountDetails> {
  const account = await openAccount(dek, details.account);
  return { ...details, account };
}

function accountListParams(query?: AccountListQuery): Record<string, string> {
  const params: Record<string, string> = {};
  if (query?.accountType) {
    params.accountType = query.accountType;
  }
  if (query?.status) {
    params.status = query.status;
  }
  if (query?.q) {
    params.q = query.q;
  }
  if (query?.sort) {
    params.sort = query.sort;
  }
  if (query?.direction) {
    params.direction = query.direction;
  }
  return params;
}

function accountListCacheKey(query?: AccountListQuery): string {
  return JSON.stringify(accountListParams(query));
}

function loadAccounts(query?: AccountListQuery): Promise<AccountListResponse> {
  return withVaultDek(async (sessionToken, dek) => {
    const response = await apiRequest(API.accounts.list, {
      sessionToken,
      params: accountListParams(query),
      schema: accountListSchema,
    });
    const items = response.items ?? [];
    const accounts = await Promise.all(items.map((item) => openAccount(dek, item)));
    return { accounts };
  });
}

async function accountNumberEncryptionEnabled(sessionToken: string): Promise<boolean> {
  const me = await fetchMe(sessionToken);
  return isE2eeEnabled(parseClientSettings(me.clientSettings ?? null), "account_number");
}

async function dekForAccountWrite(encrypt: boolean): Promise<CryptoKey | null> {
  if (!encrypt) {
    return null;
  }
  const dek = await readDEK();
  if (!dek) {
    throw new Error(VAULT_LOCKED_MESSAGE);
  }
  return dek;
}

const accountListQueryHolder: { current: AccountListQuery | undefined } = {
  current: undefined,
};

const accountListResource = createVersionedResource(() =>
  loadAccounts(accountListQueryHolder.current)
);

function invalidateLists(): void {
  accountListResource.invalidate();
}

function accountDetailsKey(params: AccountDetailsParams): string {
  return params.accountId;
}

function loadAccountDetails(params: AccountDetailsParams): Promise<AccountDetails> {
  return withVaultDek(async (sessionToken, dek) => {
    const response = await apiRequest(
      apiPath(API.accounts.metadata.get, { accountId: params.accountId }),
      {
        sessionToken,
        schema: accountDetailsSchema,
      }
    );
    return openAccountDetails(dek, response.data);
  });
}

export function readAccounts(query?: AccountListQuery): Promise<AccountListResponse> {
  accountListQueryHolder.current = query;
  return accountListResource.read();
}

/** Account list that does not read or replace the shared accounts-page cache. */
export function fetchAccounts(query?: AccountListQuery): Promise<AccountListResponse> {
  return loadAccounts(query);
}

export function readAccountDetails(params: AccountDetailsParams): Promise<AccountDetails> {
  const key = accountDetailsKey(params);
  let promise = detailsCache.get(key);
  if (!promise) {
    promise = loadAccountDetails(params);
    detailsCache.set(key, promise);
  }
  return promise;
}

function accountBalanceKey(accountId: string, on: string): string {
  return `${accountId}:${on}`;
}

export function readAccountBalance(
  accountId: string,
  on: string
): Promise<{ on: string; balance: number }> {
  const key = accountBalanceKey(accountId, on);
  let promise = balanceCache.get(key);
  if (!promise) {
    promise = fetchBalanceAsOf(accountId, on);
    balanceCache.set(key, promise);
  }
  return promise;
}

function dropBalance(accountId: string): void {
  for (const key of balanceCache.keys()) {
    if (key.startsWith(`${accountId}:`)) {
      balanceCache.delete(key);
    }
  }
}

export function invalidateAccountDetails(params: AccountDetailsParams): void {
  detailsCache.delete(accountDetailsKey(params));
  dropBalance(params.accountId);
  invalidateLists();
}

export { invalidateAllAccountCaches } from "@web/utils/api/routes/accounts/cache";

registerAccountCacheHandlers({
  invalidateAllLists: invalidateLists,
  clearDetailsCache: () => {
    detailsCache.clear();
    balanceCache.clear();
  },
});

export function useAccounts(query?: AccountListQuery): AccountListResponse {
  const key = accountListCacheKey(query);
  const prevKeyRef = useRef<string | undefined>(undefined);
  accountListQueryHolder.current = query;

  useEffect(() => {
    if (prevKeyRef.current === undefined) {
      prevKeyRef.current = key;
      return;
    }
    if (prevKeyRef.current !== key) {
      prevKeyRef.current = key;
      accountListResource.invalidate();
    }
  }, [key]);

  return accountListResource.useResource();
}

export function readBanks(): Promise<BankListResponse> {
  let cache = banksCache;
  if (!cache) {
    cache = authedRequest(API.accounts.banks.get, { schema: bankListSchema });
    banksCache = cache;
  }
  return cache;
}

export function fetchAccountFileBlob(params: AccountFileParams): Promise<Blob> {
  return withSessionToken((sessionToken) =>
    apiBlob(apiPath(API.accounts.files.download, { accountId: params.accountId }), {
      sessionToken,
      params: { statementDate: params.statementDate, format: params.format },
    })
  );
}

export async function uploadStatementFile(
  params: StatementUploadParams
): Promise<JobCreatedResponse> {
  const formData = new FormData();
  formData.append("accountId", params.accountId);
  formData.append("format", params.format);
  formData.append("file", params.file, params.file.name);
  if (params.format !== "zip") {
    formData.append("statementKind", params.statementKind ?? "monthly");
    if (params.coveredMonth) {
      formData.append("coveredMonth", params.coveredMonth);
    }
    if (params.yearKey) {
      formData.append("yearKey", params.yearKey);
    }
  }

  const response = await authedRequest(API.accounts.files.upload, {
    method: "POST",
    body: formData,
    schema: jobCreatedSchema,
  });
  return response.data;
}

// Account numbers may be end-to-end encrypted, so the server cannot spot a duplicate; this
// browser holds the key and can. Closed accounts count too.
async function assertNewNumber(payload: AccountUpdatePayload, ownId?: string): Promise<void> {
  const numberKey = (value: string) => value.replace(/\s+/g, "").toLowerCase();
  const { accounts } = await loadAccounts({ status: "all" });
  const wanted = numberKey(payload.account_number);
  const duplicate = accounts.some(
    (account) =>
      account.id !== ownId &&
      account.bank === payload.bank &&
      (account.variant ?? null) === (payload.variant ?? null) &&
      numberKey(account.accountNumber) === wanted
  );
  if (duplicate) {
    throw new ApiError(
      409,
      "An account with this bank and number already exists.",
      "CONFLICT",
      "accountNumber"
    );
  }
}

export async function createAccount(payload: AccountWritePayload): Promise<Account> {
  await assertNewNumber(payload);
  return withSessionToken(async (sessionToken) => {
    const encrypt = await accountNumberEncryptionEnabled(sessionToken);
    const dek = await dekForAccountWrite(encrypt);
    const body = await formToAccountBody(dek, payload, encrypt);
    const response = await apiRequest(API.accounts.create, {
      method: "POST",
      sessionToken,
      body,
      schema: accountSchema,
    });
    invalidateAllAccountCaches();
    return openAccount(dek, response.data);
  });
}

export async function updateAccount(
  accountId: string,
  payload: AccountUpdatePayload
): Promise<Account> {
  await assertNewNumber(payload, accountId);
  return withSessionToken(async (sessionToken) => {
    const encrypt = await accountNumberEncryptionEnabled(sessionToken);
    const dek = await dekForAccountWrite(encrypt);
    const body = await formToAccountBody(dek, payload, encrypt);
    const response = await apiRequest(apiPath(API.accounts.patch, { accountId: accountId }), {
      method: "PATCH",
      sessionToken,
      body,
      schema: accountSchema,
    });
    invalidateAllAccountCaches();
    return openAccount(dek, response.data);
  });
}

export async function deleteAccount(accountId: string): Promise<void> {
  await authedRequest(apiPath(API.accounts.delete, { accountId }), { method: "DELETE" });
  invalidateAllAccountCaches();
  invalidateAccountDetails({ accountId });
}

export function accountToFormPayload(
  account: Account,
  accountType: AccountType
): AccountWritePayload {
  return {
    bank: account.bank,
    variant: account.variant,
    account_number: account.accountNumber,
    passwords: account.passwords ?? [],
    opening_date: normalizeAccountDateInput(account.openingDate),
    closing_date: account.closingDate ? normalizeAccountDateInput(account.closingDate) : null,
    statement: account.statement
      ? {
          text_contains: account.statement.textContains,
          text_not_contains: account.statement.textNotContains,
        }
      : { text_contains: [], text_not_contains: [] },
    mail: account.mail
      ? {
          subjects: account.mail.subjects,
          body_contains: account.mail.bodyContains,
          from: account.mail.fromAddresses,
        }
      : { subjects: [], body_contains: [], from: [] },
    type: accountType,
  };
}
