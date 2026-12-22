import type { Dashboard } from "@networthdb/contracts";
import { isLiability } from "@web/utils/accounts";
import { addDays, longDate } from "@web/utils/dates";
import { money } from "@web/utils/money";

export function NetWorthHero({ dashboard }: { dashboard: Dashboard }) {
  const { opening, closing, change, byType } = dashboard.netWorth;
  const sum = (liabilities: boolean) =>
    byType
      .filter((entry) => isLiability(entry.accountType) === liabilities)
      .reduce((total, entry) => total + entry.amount, 0);
  const assets = sum(false);
  const debts = -sum(true);
  // The bar only compares amounts on their usual side: an overpaid card is no debt.
  const [assetPart, debtPart] = [Math.max(0, assets), Math.max(0, debts)];
  const share =
    assetPart + debtPart > 0 ? Math.round((100 * assetPart) / (assetPart + debtPart)) : 0;

  return (
    <section
      aria-label="Net Worth"
      className="grid items-end gap-x-8 gap-y-4 bg-hero px-4 py-4 text-white md:grid-cols-2 md:px-[30px] md:py-[26px]"
    >
      <div className="min-w-0">
        <h2 className="font-sans text-[11px] font-semibold tracking-[0.08em] text-[#aeb9c8] uppercase">
          Net Worth · {longDate(dashboard.to)}
        </h2>
        <p className="figure mt-2 text-[clamp(34px,10vw,60px)] leading-[1.05] tracking-[-0.02em]">
          {money(closing)}
        </p>
        <p className="mt-2 text-sm text-[#d6dee8]">
          {change !== 0 && (
            <span
              className={`num font-semibold ${change > 0 ? "text-[#7fdb9d]" : "text-[#ffab85]"}`}
            >
              {change > 0 ? "▲" : "▼"} {money(Math.abs(change))}{" "}
            </span>
          )}
          {change === 0 && "No change "}since <span className="num">{money(opening)}</span> on{" "}
          {longDate(addDays(dashboard.from, -1))}
        </p>
      </div>
      <div className="min-w-0 text-[12.5px] text-[#d6dee8]">
        <div className="flex justify-between gap-3">
          <span>
            Assets <b className="num font-semibold text-white">{money(assets)}</b>
          </span>
          <span>
            Liabilities <b className="num font-semibold text-white">{money(debts)}</b>
          </span>
        </div>
        {assetPart + debtPart > 0 && (
          <>
            <div className="mt-2 flex h-3 gap-0.5 md:h-[18px]" aria-hidden>
              <span className="bg-bar-in" style={{ flexGrow: assetPart }} />
              <span className="bg-bar-out" style={{ flexGrow: debtPart }} />
            </div>
            <div className="mt-1.5 flex justify-between text-xs text-[#aeb9c8]">
              <span>{share}% Assets</span>
              <span>{100 - share}% Debt</span>
            </div>
          </>
        )}
      </div>
    </section>
  );
}
