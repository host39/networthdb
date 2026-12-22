import type { AccountListItem, NetWorth } from "@networthdb/contracts";
import { accountPath } from "@web/routes/path";
import { accountName, isLiability, typeGroup } from "@web/utils/accounts";
import { money } from "@web/utils/money";
import { Link } from "react-router-dom";

type Group = { name: string; amount: number; accounts: AccountListItem[] };

function groups(netWorth: NetWorth, accounts: AccountListItem[], liabilities: boolean): Group[] {
  return netWorth.byType
    .filter((entry) => isLiability(entry.accountType) === liabilities)
    .map((entry) => {
      const own = accounts.filter((account) => account.accountType === entry.accountType);
      const total = own.reduce((sum, account) => sum + account.currentBalance, 0);
      return {
        name: typeGroup(entry.accountType),
        amount: entry.amount,
        // Accounts carry today's balance: for a period that ended earlier only the type has one.
        accounts:
          total === entry.amount ? own.filter((account) => account.currentBalance !== 0) : [],
      };
    })
    .filter((group) => group.amount !== 0 || group.accounts.length > 0)
    .sort((a, b) => Math.abs(b.amount) - Math.abs(a.amount));
}

export function BalanceSheet({
  netWorth,
  accounts,
}: {
  netWorth: NetWorth;
  accounts: AccountListItem[];
}) {
  return (
    <section aria-label="Assets and Liabilities" className="grid gap-x-12 gap-y-5 md:grid-cols-2">
      <Side title="Assets" groups={groups(netWorth, accounts, false)} />
      <Side title="Liabilities" groups={groups(netWorth, accounts, true)} />
    </section>
  );
}

function tone(amount: number): string {
  return amount < 0 ? "text-money-out" : "";
}

function Side({ title, groups }: { title: string; groups: Group[] }) {
  const total = groups.reduce((sum, group) => sum + group.amount, 0);
  return (
    <div className="min-w-0">
      <h2 className="rule-heading">
        {title}
        <span className={`figure ${tone(total)}`}>{money(total)}</span>
      </h2>
      {groups.length === 0 && <p className="py-2 text-muted">None</p>}
      {groups.map((group) => (
        <div key={group.name}>
          <p className="flex items-baseline py-1.5 font-semibold">
            <span className="truncate">{group.name}</span>
            <span className="leader" />
            <span className={`num whitespace-nowrap ${tone(group.amount)}`}>
              {money(group.amount)}
            </span>
          </p>
          {group.accounts.map((account) => (
            <p
              key={account.id}
              className="flex items-baseline py-1.5 pl-4 text-[12.5px] text-muted"
            >
              <Link
                to={accountPath(account.id)}
                className="truncate text-inherit no-underline hover:underline"
              >
                {accountName(account)}
              </Link>
              <span className="leader" />
              <span className="num whitespace-nowrap">{money(account.currentBalance)}</span>
            </p>
          ))}
        </div>
      ))}
    </div>
  );
}
