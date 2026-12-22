import type { Cashflow } from "@networthdb/contracts";
import path from "@web/routes/path";
import { count } from "@web/utils/count";
import { money } from "@web/utils/money";
import { Link } from "react-router-dom";

/** What imports left for a person to sort out. Nothing is shown when there is nothing. */
export function Review({ cashflow }: { cashflow: Cashflow }) {
  const cards = [
    {
      title: "Uncategorized Spend",
      amount: cashflow.uncategorizedSpend,
      transactions: cashflow.uncategorizedSpendCount,
      show: "uncategorized",
      bar: "bg-bar-none",
    },
    {
      title: "Still on Unknown",
      amount: cashflow.unknownCounterpart,
      transactions: cashflow.unknownCounterpartCount,
      show: "unknown",
      bar: "bg-bar-out",
    },
  ].filter((card) => card.transactions > 0);
  if (cards.length === 0) return null;
  return (
    <section aria-label="Needs Review" className="grid gap-3 md:grid-cols-2 md:gap-4">
      {cards.map((card) => (
        <div key={card.show} className="card flex min-w-0 items-center gap-3.5 px-4 py-3.5">
          <span className={`w-2 self-stretch ${card.bar}`} aria-hidden />
          <div className="min-w-0 flex-1">
            <h2 className="section-label font-sans">{card.title}</h2>
            <p className="mt-0.5 flex flex-wrap items-baseline gap-x-2.5">
              <span className="figure text-[22px]">{money(card.amount)}</span>
              <span className="text-muted">{count(card.transactions, "Transaction")}</span>
            </p>
          </div>
          <Link to={`${path.transactions}?show=${card.show}`} className="btn">
            Review
          </Link>
        </div>
      ))}
    </section>
  );
}
