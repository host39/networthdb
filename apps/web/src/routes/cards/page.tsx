import type { AccountListItem, CardBenefit, CardCatalog } from "@networthdb/contracts";
import { useQuery } from "@tanstack/react-query";
import { accountsQuery, cardsQuery } from "@web/api/queries";
import { Dialog } from "@web/components/Ui/Dialog";
import { FilterChip } from "@web/components/Ui/FilterChip";
import { Empty, Loaded, Page } from "@web/components/Ui/Page";
import { bankName } from "@web/utils/accounts";
import { count } from "@web/utils/count";
import { longDate } from "@web/utils/dates";
import { useState } from "react";
import { useSearchParams } from "react-router-dom";

const cardId = (card: { bank: string; variant: string }) => `${card.bank}/${card.variant}`;

/** The catalog entries of the cards a person holds. */
export function ownCards(accounts: AccountListItem[]): Set<string> {
  return new Set(
    accounts
      .filter((account) => account.accountType === "credit_card" && account.closingDate === null)
      .map(({ bank, variant }) => cardId({ bank, variant: variant ?? "default" }))
  );
}

type Which = "yours_first" | "yours" | "name";
type Selection = { card: string; slot: string };

const STATUS: Record<CardBenefit["status"], { label: string; className: string }> = {
  yes: { label: "Yes", className: "pill-good" },
  conditional: { label: "Conditional", className: "pill-caution" },
  depends: { label: "Depends", className: "pill-other" },
  unknown: { label: "Unknown", className: "" },
  not_offered: { label: "NA", className: "pill-empty" },
};

const CONFIDENCE: Record<CardBenefit["confidence"], string> = {
  verified_mitc: "Verified From MITC",
  verified_product_page: "Verified From Product Page",
  conflict: "Sources Disagree",
  unknown: "Unknown",
};

const researched = (card: CardCatalog) =>
  card.benefits.some((benefit) => benefit.status !== "unknown");

export default function CardsPage() {
  const cards = useQuery(cardsQuery);
  const accounts = useQuery(accountsQuery);
  const [parameters, setParameters] = useSearchParams();
  const [which, setWhich] = useState<Which>("yours_first");
  const [section, setSection] = useState("");
  const [bank, setBank] = useState("");
  const [every, setEvery] = useState<"researched" | "all">("researched");
  const [selection, setSelection] = useState<Selection>();

  const own = ownCards(accounts.data ?? []);
  const isOwn = (card: CardCatalog) => own.has(cardId(card));
  const all = cards.data ?? [];
  const shown = all
    .filter(
      (card) =>
        (which !== "yours" || isOwn(card)) &&
        (!bank || card.bank === bank) &&
        (every === "all" || researched(card) || isOwn(card))
    )
    .sort(
      (a, b) =>
        (which === "yours_first" ? Number(isOwn(b)) - Number(isOwn(a)) : 0) ||
        a.displayName.localeCompare(b.displayName)
    );
  const slots = all[0]?.benefits ?? [];
  const sections = [...new Set(slots.map((slot) => slot.group))].filter(
    (group) => !section || group === section
  );
  const wanted = parameters.get("card");
  const first = shown.find((card) => cardId(card) === wanted) ?? shown[0];
  const picked = shown.find((card) => cardId(card) === selection?.card);
  const benefit = picked?.benefits.find(({ slot }) => slot === selection?.slot);

  const banks = [...new Set(all.map((card) => card.bank))].sort();
  return (
    <Page title="Card Benefits">
      <search className="flex flex-wrap items-center gap-1.5">
        <FilterChip<Which>
          name="Cards"
          neutral="yours_first"
          value={which}
          choices={[
            { value: "yours_first", label: "Yours First" },
            { value: "yours", label: "Only Yours" },
            { value: "name", label: "By Name" },
          ]}
          onChange={setWhich}
        />
        <FilterChip
          name="Section"
          neutral=""
          value={section}
          choices={[
            { value: "", label: "All" },
            ...[...new Set(slots.map((slot) => slot.group))].map((group) => ({
              value: group,
              label: group,
            })),
          ]}
          onChange={setSection}
        />
        <FilterChip
          name="Bank"
          neutral=""
          value={bank}
          choices={[
            { value: "", label: "All" },
            ...banks.map((name) => ({ value: name, label: bankName(name) })),
          ]}
          onChange={setBank}
        />
        <FilterChip
          name="Show"
          neutral="researched"
          value={every}
          choices={[
            { value: "researched", label: "Researched Cards Only" },
            { value: "all", label: "Every Card" },
          ]}
          onChange={setEvery}
        />
        <span className="ml-auto text-xs text-muted">
          {count(shown.length, "Card")} · {count(slots.length, "Benefit")}
        </span>
      </search>
      <Loaded queries={[cards, accounts]}>
        {() =>
          !first ? (
            <Empty title="No Card Matches">
              {which === "yours" && "Add a credit card account with its card name to see it here."}
            </Empty>
          ) : (
            <>
              <div className="hidden items-start gap-3.5 md:grid lg:grid-cols-[minmax(0,1fr)_300px]">
                <Matrix
                  cards={shown}
                  sections={sections}
                  isOwn={isOwn}
                  highlight={wanted}
                  selection={selection}
                  onSelect={setSelection}
                />
                <aside className="lg:sticky lg:top-20">
                  {picked && benefit ? (
                    <section className="card card-body" aria-label="Benefit">
                      <p className="section-label">{fullName(picked)}</p>
                      <h2 className="mt-2 mb-2 text-base capitalize">{benefit.label}</h2>
                      <Benefit card={picked} benefit={benefit} />
                    </section>
                  ) : (
                    <p className="card card-body text-muted">
                      Choose a cell to read its conditions and sources.
                    </p>
                  )}
                </aside>
              </div>
              <OneCard
                cards={shown}
                card={first}
                sections={sections}
                isOwn={isOwn}
                onCard={(card) => setParameters({ card: cardId(card) }, { replace: true })}
                onBenefit={(slot) => setSelection({ card: cardId(first), slot })}
              />
              {picked && benefit && (
                <PhoneBenefit
                  card={picked}
                  benefit={benefit}
                  onClose={() => setSelection(undefined)}
                />
              )}
            </>
          )
        }
      </Loaded>
    </Page>
  );
}

const fullName = (card: CardCatalog) => `${bankName(card.bank)} ${card.displayName}`;

function Status({ benefit }: { benefit: CardBenefit }) {
  const { label, className } = STATUS[benefit.status];
  return <span className={`pill ${className}`}>{label}</span>;
}

function Matrix({
  cards,
  sections,
  isOwn,
  highlight,
  selection,
  onSelect,
}: {
  cards: CardCatalog[];
  sections: string[];
  isOwn: (card: CardCatalog) => boolean;
  /** The card a search led to. */
  highlight: string | null;
  selection?: Selection;
  onSelect: (selection: Selection) => void;
}) {
  const slots = cards[0]?.benefits ?? [];
  const tint = (card: CardCatalog) =>
    isOwn(card) || cardId(card) === highlight ? "bg-selected" : "";
  return (
    <section className="card max-h-[calc(100dvh-190px)] overflow-auto" aria-label="Comparison">
      <table className="data-table w-max min-w-full border-separate! border-spacing-0">
        <thead>
          <tr>
            <th className="sticky top-0 left-0 z-20 w-44 min-w-44 bg-surface">Benefit</th>
            {cards.map((card) => (
              <th
                key={cardId(card)}
                ref={(cell) => {
                  if (cell && cardId(card) === highlight) {
                    cell.scrollIntoView({ block: "nearest", inline: "center" });
                  }
                }}
                className="sticky top-0 z-10 w-36 min-w-36 bg-surface p-0! align-bottom tracking-normal! normal-case!"
              >
                <span className={`flex h-full flex-col gap-0.5 px-2.5 py-2 ${tint(card)}`}>
                  <span className="text-[13px] whitespace-normal text-ink">{card.displayName}</span>
                  <span className="font-normal">{bankName(card.bank)}</span>
                  {isOwn(card) && <span className="pill pill-accent self-start">Your Card</span>}
                </span>
              </th>
            ))}
          </tr>
        </thead>
        {sections.map((section) => (
          <tbody key={section}>
            <tr>
              <th
                colSpan={cards.length + 1}
                className="border-b-line-soft! border-b! bg-surface-2"
                scope="rowgroup"
              >
                <span className="sticky left-2.5">{section}</span>
              </th>
            </tr>
            {slots
              .filter((slot) => slot.group === section)
              .map((slot) => (
                <tr key={slot.slot}>
                  <td className="sticky left-0 bg-surface font-medium capitalize">{slot.label}</td>
                  {cards.map((card) => {
                    const benefit = card.benefits.find((each) => each.slot === slot.slot);
                    const id = cardId(card);
                    const chosen = selection?.card === id && selection.slot === slot.slot;
                    return (
                      <td key={id} className={tint(card)}>
                        {benefit && (
                          <button
                            type="button"
                            aria-pressed={chosen}
                            aria-label={`${card.displayName}, ${slot.label}, ${STATUS[benefit.status].label}`}
                            className={`rounded-[2px] ${chosen ? "outline-2 outline-accent" : ""}`}
                            onClick={() => onSelect({ card: id, slot: slot.slot })}
                          >
                            <Status benefit={benefit} />
                          </button>
                        )}
                      </td>
                    );
                  })}
                </tr>
              ))}
          </tbody>
        ))}
      </table>
    </section>
  );
}

/** On a phone: one card at a time. */
function OneCard({
  cards,
  card,
  sections,
  isOwn,
  onCard,
  onBenefit,
}: {
  cards: CardCatalog[];
  card: CardCatalog;
  sections: string[];
  isOwn: (card: CardCatalog) => boolean;
  onCard: (card: CardCatalog) => void;
  onBenefit: (slot: string) => void;
}) {
  return (
    <div className="flex flex-col gap-2.5 md:hidden">
      <div className="-mx-3 flex gap-1.5 overflow-x-auto px-3">
        {cards.map((each) => (
          <button
            key={cardId(each)}
            type="button"
            className="chip"
            data-on={each === card}
            aria-pressed={each === card}
            onClick={() => onCard(each)}
          >
            {each.displayName}
          </button>
        ))}
      </div>
      <div className="card card-body flex items-start justify-between gap-3">
        <div>
          <h2 className="font-sans text-[15px]">{fullName(card)}</h2>
          <p className="text-xs text-muted">Researched {longDate(card.researchedAt)}</p>
        </div>
        {isOwn(card) && <span className="pill pill-accent">Your Card</span>}
      </div>
      <div className="card">
        {sections.map((section) => (
          <section key={section} aria-label={section}>
            <h3 className="section-label px-3 pt-3 pb-1.5 font-sans">{section}</h3>
            {card.benefits
              .filter((benefit) => benefit.group === section)
              .map((benefit) => (
                <button
                  key={benefit.slot}
                  type="button"
                  className="data-row min-h-10 w-full px-3 text-left"
                  onClick={() => onBenefit(benefit.slot)}
                >
                  <span className="capitalize">{benefit.label}</span>
                  <Status benefit={benefit} />
                </button>
              ))}
          </section>
        ))}
      </div>
    </div>
  );
}

function PhoneBenefit({
  card,
  benefit,
  onClose,
}: {
  card: CardCatalog;
  benefit: CardBenefit;
  onClose: () => void;
}) {
  // Wider screens show it beside the table.
  if (window.matchMedia("(min-width: 768px)").matches) return null;
  const title = benefit.label.replace(/\b[a-z]/g, (letter) => letter.toUpperCase());
  return (
    <Dialog title={title} subtitle={fullName(card)} onClose={onClose}>
      <Benefit card={card} benefit={benefit} />
    </Dialog>
  );
}

function Benefit({ card, benefit }: { card: CardCatalog; benefit: CardBenefit }) {
  const offered = benefit.status !== "not_offered";
  return (
    <>
      <Status benefit={benefit} />
      <p className="mt-2">{offered ? benefit.summary : "This card does not offer it."}</p>
      {benefit.conditions.length > 0 && (
        <ul className="mt-2 list-disc pl-4 text-muted">
          {benefit.conditions.map((condition) => (
            <li key={condition.summary}>{condition.summary}</li>
          ))}
        </ul>
      )}
      {benefit.notes && <p className="mt-2 text-xs text-muted">{benefit.notes}</p>}
      <div className="data-row mt-3">
        <span className="text-muted">Confidence</span>
        <b className="text-right font-semibold">{CONFIDENCE[benefit.confidence]}</b>
      </div>
      <div className="data-row">
        <span className="text-muted">Researched</span>
        <b className="font-semibold">{longDate(card.researchedAt)}</b>
      </div>
      {card.sources.length > 0 && (
        <>
          <h3 className="section-label mt-2 mb-1 font-sans">Sources</h3>
          <ul className="flex flex-col gap-1.5">
            {card.sources.map((source) => (
              <li key={source.url}>
                <a href={source.url} target="_blank" rel="noreferrer">
                  {source.label}
                </a>
              </li>
            ))}
          </ul>
        </>
      )}
      <p className="mt-3 border-t border-line-soft pt-2 text-xs text-muted">{card.disclaimer}</p>
    </>
  );
}
