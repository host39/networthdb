import type { Bucket, Dashboard, SeriesPoint } from "@networthdb/contracts";
import { Segmented } from "@web/components/Ui/Controls";
import { count } from "@web/utils/count";
import { addDays, monthName, monthYear, shortDate } from "@web/utils/dates";
import { money, signedMoney } from "@web/utils/money";
import { regroup } from "@web/utils/series";
import { useState } from "react";

const BUCKETS: { value: Bucket; label: string }[] = [
  { value: "day", label: "Day" },
  { value: "week", label: "Week" },
  { value: "month", label: "Month" },
];

export function Cashflow({ dashboard }: { dashboard: Dashboard }) {
  const { cashflow } = dashboard;
  const tiles = [
    {
      name: "Income",
      value: money(cashflow.income),
      note: count(cashflow.incomeCount, "Transaction"),
      line: "border-bar-in",
    },
    {
      name: "Spend",
      value: money(cashflow.spend),
      note: count(cashflow.spendCount, "Transaction"),
      line: "border-bar-out",
    },
    {
      name: "Transfers",
      value: money(cashflow.transfer),
      note: "Between Your Accounts",
      line: "border-bar-move",
    },
    {
      name: "Net",
      value: signedMoney(cashflow.net),
      note: "Income Minus Spend",
      line: "border-ink",
    },
  ];
  return (
    <section
      aria-label="Money In, Money Out"
      className="grid items-end gap-x-12 gap-y-6 md:grid-cols-[1fr_1.25fr]"
    >
      <div className="min-w-0">
        <h2 className="rule-heading mb-3.5">Money In, Money Out</h2>
        <div className="grid grid-cols-2 gap-x-6 gap-y-4">
          {tiles.map((tile) => (
            <div key={tile.name} className={`min-w-0 border-t-4 pt-2 ${tile.line}`}>
              <h3 className="section-label font-sans">{tile.name}</h3>
              <p className="figure mt-1 text-[clamp(19px,5.5vw,26px)] leading-snug">{tile.value}</p>
              <p className="text-xs text-muted">{tile.note}</p>
            </div>
          ))}
        </div>
      </div>
      <Chart key={dashboard.bucket} dashboard={dashboard} />
    </section>
  );
}

/** The most labels that fit under the bars. */
const LABELS = 12;

function Chart({ dashboard }: { dashboard: Dashboard }) {
  const [by, setBy] = useState(dashboard.bucket);
  const options = BUCKETS.slice(BUCKETS.findIndex((option) => option.value === dashboard.bucket));
  const points =
    by === dashboard.bucket || by === "day" ? dashboard.series : regroup(dashboard.series, by);
  const most = Math.max(1, ...points.flatMap((point) => [point.income, point.spend]));
  const every = Math.ceil(points.length / LABELS);
  return (
    <figure className="min-w-0">
      <figcaption className="mb-3.5 flex items-center justify-between gap-3">
        <span className="section-label">By {by}</span>
        {options.length > 1 && (
          <Segmented label="Bars" value={by} options={options} onChange={setBy} />
        )}
      </figcaption>
      <ul className="flex h-[168px] items-stretch border-b border-line-strong">
        {points.map((point, index) => (
          <li key={point.bucketStart} className="group relative flex min-w-0 flex-1 flex-col">
            <span className="sr-only">
              {title(point, by)}: income {money(point.income)}, spend {money(point.spend)}
            </span>
            <span aria-hidden className="flex flex-1 items-end justify-center gap-[8%] px-[12%]">
              <Bar amount={point.income} most={most} className="bg-bar-in" />
              <Bar amount={point.spend} most={most} className="bg-bar-out" />
            </span>
            <span aria-hidden className="h-6 pt-1 text-center text-xs whitespace-nowrap text-muted">
              {index % every === 0 && label(point, by)}
            </span>
            <Tip point={point} by={by} side={index < points.length / 2 ? "left-0" : "right-0"} />
          </li>
        ))}
      </ul>
    </figure>
  );
}

function Bar({ amount, most, className }: { amount: number; most: number; className: string }) {
  return (
    <span
      className={`max-w-4 flex-1 ${className}`}
      style={{ height: `${(100 * amount) / most}%`, minHeight: amount > 0 ? 2 : 0 }}
    />
  );
}

function Tip({ point, by, side }: { point: SeriesPoint; by: Bucket; side: string }) {
  return (
    <span
      aria-hidden
      className={`menu pointer-events-none absolute top-0 z-10 hidden px-3 py-2 text-xs whitespace-nowrap group-hover:block ${side}`}
    >
      <b className="font-semibold">{title(point, by)}</b>
      <br />
      Income <span className="num">{money(point.income)}</span>
      <br />
      Spend <span className="num">{money(point.spend)}</span>
    </span>
  );
}

function label(point: SeriesPoint, by: Bucket): string {
  return by === "month" ? monthName(point.bucketStart) : shortDate(point.bucketStart);
}

function title(point: SeriesPoint, by: Bucket): string {
  if (by === "month") return monthYear(point.bucketStart);
  if (by === "day") return shortDate(point.bucketStart);
  return `${shortDate(point.bucketStart)} – ${shortDate(addDays(point.bucketStart, 6))}`;
}
