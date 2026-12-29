import type { AccountListItem, AccountType } from "@networthdb/contracts";
import { updateAccount } from "@web/api/books";
import { useFetchWrite } from "@web/api/fetch-hooks";
import { useAccounts } from "@web/api/reads";
import { useStatementOverview } from "@web/components/Accounts/StatementStatus";
import { ConfirmDialog } from "@web/components/Ui/ConfirmDialog";
import { Empty, Loaded, Page } from "@web/components/Ui/Page";
import { AccountFilters, groupAccounts } from "@web/routes/accounts/page";
import path, { accountPath } from "@web/routes/path";
import { accountName, bankName, hasStatements, maskedNumber, typeGroup } from "@web/utils/accounts";
import { count } from "@web/utils/count";
import { longDate } from "@web/utils/dates";
import { money } from "@web/utils/money";
import { useState } from "react";
import { Link } from "react-router-dom";

export default function ClosedAccountsPage() {
  const accounts = useAccounts();
  const [type, setType] = useState<AccountType | "">("");
  const [word, setWord] = useState("");
  const [sort, setSort] = useState<"balance" | "name">("balance");
  const [reopening, setReopening] = useState<AccountListItem | null>(null);
  const reopen = useFetchWrite((id: string) => updateAccount(id, { closingDate: null }), {
    quiet: true,
    done: "Account reopened",
  });
  const closed = (accounts.data ?? []).filter((account) => account.closingDate !== null);
  const groups = groupAccounts(closed, { type, word, sort });
  return (
    <Page title="Closed Accounts" back={{ to: path.accounts, label: "Accounts" }}>
      <AccountFilters
        status="closed"
        type={type}
        word={word}
        sort={sort}
        onType={setType}
        onWord={setWord}
        onSort={setSort}
      />
      <Loaded queries={[accounts]}>
        {() =>
          groups.length === 0 ? (
            <Empty title={closed.length === 0 ? "No Closed Accounts" : "No Account Matches"}>
              {closed.length === 0 && "Give an account a closing date to move it here."}
            </Empty>
          ) : (
            groups.map((group) => (
              <section key={group.type} aria-label={typeGroup(group.type)} className="card">
                <h2 className="px-3.5 pt-3.5 pb-1 text-base">{typeGroup(group.type)}</h2>
                <ul className="md:hidden">
                  {group.accounts.map((account) => (
                    <ClosedItem
                      key={account.id}
                      account={account}
                      onReopen={() => setReopening(account)}
                    />
                  ))}
                </ul>
                <div className="hidden overflow-x-auto md:block">
                  <table className="data-table min-w-[720px] table-fixed">
                    <thead>
                      <tr>
                        <th className="w-[26%]">Account</th>
                        <th>Number</th>
                        <th>Opened</th>
                        <th>Closed</th>
                        <th>Statements</th>
                        <th className="right">Final Balance</th>
                        <th className="w-24" aria-label="Actions" />
                      </tr>
                    </thead>
                    <tbody>
                      {group.accounts.map((account) => (
                        <ClosedRow
                          key={account.id}
                          account={account}
                          onReopen={() => setReopening(account)}
                        />
                      ))}
                    </tbody>
                  </table>
                </div>
              </section>
            ))
          )
        }
      </Loaded>
      {reopening && (
        <ConfirmDialog
          title={`Reopen ${accountName(reopening)}?`}
          action="Reopen"
          onConfirm={() => reopen.mutateAsync(reopening.id)}
          onClose={() => setReopening(null)}
        >
          Its closing date is removed, and it is back among the open accounts.
        </ConfirmDialog>
      )}
    </Page>
  );
}

type ClosedProps = { account: AccountListItem; onReopen: () => void };

function ClosedItem({ account, onReopen }: ClosedProps) {
  return (
    <li className="flex items-center gap-3 border-t border-line-soft px-3 py-2.5">
      <div className="min-w-0 flex-1">
        <Link
          to={accountPath(account.id)}
          className="block truncate font-semibold text-ink no-underline"
        >
          {accountName(account)}
        </Link>
        <span className="text-xs text-muted">
          {account.closingDate && `Closed ${longDate(account.closingDate)}`}
        </span>
      </div>
      <span className="num">{money(account.currentBalance)}</span>
      <button type="button" className="btn btn-small" onClick={onReopen}>
        Reopen
      </button>
    </li>
  );
}

function ClosedRow({ account, onReopen }: ClosedProps) {
  const { data: overview } = useStatementOverview(account.id, hasStatements(account.accountType));
  const statements = overview?.statements.length ?? 0;
  return (
    <tr>
      <td>
        <Link
          to={accountPath(account.id)}
          className="block truncate font-semibold text-ink no-underline hover:underline"
        >
          {accountName(account)}
        </Link>
        <span className="text-xs text-muted">{bankName(account.bank)}</span>
      </td>
      <td className="mono">{maskedNumber(account.accountNumber)}</td>
      <td>{longDate(account.openingDate)}</td>
      <td>{account.closingDate && longDate(account.closingDate)}</td>
      <td className="text-muted">
        {statements > 0 ? count(statements, "Statement") : "No Statements"}
      </td>
      <td className="right num">{money(account.currentBalance)}</td>
      <td className="right">
        <button type="button" className="btn btn-small" onClick={onReopen}>
          Reopen
        </button>
      </td>
    </tr>
  );
}
