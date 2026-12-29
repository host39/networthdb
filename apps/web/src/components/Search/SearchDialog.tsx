import { listTransactions } from "@web/api/books";
import { useRead } from "@web/api/fetch-hooks";
import { useAccounts, useCards, useRules } from "@web/api/reads";
import { useChoices } from "@web/components/Forms/choices";
import path, { accountPath } from "@web/routes/path";
import { accountName, bankName, maskedNumber, typeName } from "@web/utils/accounts";
import { countAll } from "@web/utils/count";
import { shortDate } from "@web/utils/dates";
import { ownParty } from "@web/utils/ledger";
import { money } from "@web/utils/money";
import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import type { IconType } from "react-icons";
import {
  LuCreditCard,
  LuFileText,
  LuLandmark,
  LuListChecks,
  LuSearch,
  LuTag,
} from "react-icons/lu";
import { useNavigate } from "react-router-dom";

type Result = { key: string; label: string; note: string; to: string; icon: IconType };
type Section = { title: string; results: Result[] };

const EACH = 4;
const TYPING_MS = 200;
/** One letter would match nearly everything. */
const SHORTEST = 2;

const search = (values: Record<string, string>) => `?${new URLSearchParams(values)}`;

function useResults(word: string): { sections: Section[]; searching: boolean } {
  const term = word.trim();
  const wanted = term.toLowerCase();
  const enabled = wanted.length >= SHORTEST;
  const choices = useChoices();
  const { data: accounts = [] } = useAccounts();
  const { data: groups = [] } = useRules(enabled);
  const { data: cards = [] } = useCards(enabled);
  const query = { word: term };
  const page = { limit: EACH };
  const found = useRead({
    key: `transactions:${JSON.stringify([null, query, page])}`,
    load: (signal) => listTransactions(undefined, query, page, signal),
    enabled,
  });
  if (!enabled) return { sections: [], searching: false };
  const has = (...texts: string[]) => texts.join(" ").toLowerCase().includes(wanted);

  const transactions: Result[] = (found.data?.items ?? []).map((row) => ({
    key: row.id,
    label: `${row.description} · ${money(row.amount)}`,
    note: `${accountName(ownParty(row))} · ${shortDate(row.date)}`,
    // The day alone would hide it among filters; its own words find it.
    to: `${accountPath(ownParty(row).id)}${search({ word: row.description })}`,
    icon: LuFileText,
  }));
  const total = found.data?.total ?? 0;
  if (total > transactions.length) {
    transactions.push({
      key: "all",
      label: `Show ${countAll(total, "Match", "Matches")}`,
      note: "Every Account",
      to: `${path.transactions}${search({ word: term })}`,
      icon: LuFileText,
    });
  }
  const sections: Section[] = [
    {
      title: "Accounts",
      results: accounts
        .filter((account) => has(accountName(account), bankName(account.bank)))
        .slice(0, EACH)
        .map((account) => ({
          key: account.id,
          label: accountName(account),
          note: `${typeName(account.accountType)} · ${maskedNumber(account.accountNumber)}`,
          to: accountPath(account.id),
          icon: LuLandmark,
        })),
    },
    { title: "Transactions", results: transactions },
    {
      title: "Rules",
      results: groups
        .flatMap(({ group, rules }) => rules.map((rule) => ({ group, rule })))
        .filter(({ rule }) => has(rule.title))
        .slice(0, EACH)
        .map(({ group, rule }) => ({
          key: rule.id,
          label: rule.title,
          note: group.title,
          to: `${path.rules}${search({ word: rule.title })}`,
          icon: LuListChecks,
        })),
    },
    {
      title: "Categories and Tags",
      results: [
        ...choices.categories.flatMap((category) => [
          {
            key: category.id,
            label: category.name,
            note: "Category",
            to: `${path.transactions}${search({ category: category.id })}`,
            icon: LuTag,
          },
          ...category.subcategories.map((child) => ({
            key: child.id,
            label: `${category.name} › ${child.name}`,
            note: "Subcategory",
            to: `${path.transactions}${search({ category: category.id, subcategory: child.id })}`,
            icon: LuTag,
          })),
        ]),
        ...choices.tags.map((tag) => ({
          key: tag.id,
          label: tag.name,
          note: "Tag",
          to: `${path.transactions}${search({ tag: tag.id })}`,
          icon: LuTag,
        })),
      ]
        .filter((result) => has(result.label))
        .slice(0, EACH),
    },
    {
      title: "Card Benefits",
      results: cards
        .filter((card) => has(card.displayName, bankName(card.bank)))
        .slice(0, EACH)
        .map((card) => ({
          key: `${card.bank}/${card.variant}`,
          label: `${bankName(card.bank)} ${card.displayName}`,
          note: "Compare",
          to: `${path.cards}${search({ card: `${card.bank}/${card.variant}` })}`,
          icon: LuCreditCard,
        })),
    },
  ];
  return {
    sections: sections.filter((section) => section.results.length > 0),
    searching: found.isFetching,
  };
}

/** Finds anything by a word. Arrow keys move, Enter opens. */
export function SearchDialog({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [text, setText] = useState("");
  const [word, setWord] = useState("");
  const [at, setAt] = useState(0);
  const navigate = useNavigate();
  useEffect(() => {
    const element = dialog.current;
    if (element && !element.open) element.showModal();
    return () => element?.close();
  }, []);
  useEffect(() => {
    const timer = setTimeout(() => {
      setWord(text);
      setAt(0);
    }, TYPING_MS);
    return () => clearTimeout(timer);
  }, [text]);

  const { sections, searching } = useResults(word);
  const results = sections.flatMap((section) => section.results);
  const open = (result: Result | undefined) => {
    if (!result) return;
    onClose();
    navigate(result.to);
  };
  const press = (event: KeyboardEvent) => {
    if (event.key === "Enter") {
      event.preventDefault();
      // What was typed last is not looked up yet.
      if (text === word) open(results[at]);
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      if (results.length > 0) setAt((at + step + results.length) % results.length);
    }
  };
  const chosen = results[at];
  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: a press outside is the pointer's way; keyboards use Escape
    <dialog
      ref={dialog}
      aria-label="Search"
      className="dialog md:mt-20 md:mb-auto md:max-w-[720px]"
      onCancel={(event) => {
        event.preventDefault();
        onClose();
      }}
      onClick={(event) => {
        if (event.target === dialog.current) onClose();
      }}
    >
      <div className="flex max-h-[inherit] flex-col">
        <div className="flex items-center gap-3 border-b border-line-soft px-[18px] py-3.5">
          <LuSearch size={18} aria-hidden className="flex-none text-muted" />
          <input
            role="combobox"
            aria-expanded={results.length > 0}
            aria-controls="search-results"
            aria-activedescendant={chosen ? `search-${chosen.key}` : undefined}
            aria-label="Search everything"
            placeholder="Accounts, transactions, rules, categories, cards"
            className="min-w-0 flex-1 bg-transparent text-base outline-none"
            value={text}
            onChange={(event) => setText(event.target.value)}
            onKeyDown={press}
          />
          <button type="button" aria-label="Close" onClick={onClose}>
            <kbd>Esc</kbd>
          </button>
        </div>
        <div
          id="search-results"
          role="listbox"
          aria-label="Results"
          className="min-h-0 flex-1 overflow-y-auto pb-2"
        >
          {sections.map((section) => (
            // biome-ignore lint/a11y/useSemanticElements: options of a listbox are grouped by role
            <div key={section.title} role="group" aria-label={section.title}>
              <p className="section-label px-[18px] pt-3 pb-1.5">{section.title}</p>
              {section.results.map((result) => (
                <ResultRow
                  key={result.key}
                  result={result}
                  chosen={result === chosen}
                  onOpen={() => open(result)}
                />
              ))}
            </div>
          ))}
          {results.length === 0 && (
            <p role="status" className="px-[18px] py-6 text-center text-muted">
              {word.trim().length < SHORTEST
                ? "Type at least two letters"
                : searching
                  ? "Searching"
                  : "Nothing Found"}
            </p>
          )}
        </div>
      </div>
    </dialog>
  );
}

function ResultRow({
  result,
  chosen,
  onOpen,
}: {
  result: Result;
  chosen: boolean;
  onOpen: () => void;
}) {
  const row = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (chosen) row.current?.scrollIntoView({ block: "nearest" });
  }, [chosen]);
  const Icon = result.icon;
  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: the search field handles the keys
    <div
      ref={row}
      id={`search-${result.key}`}
      role="option"
      tabIndex={-1}
      aria-selected={chosen}
      className={`flex min-h-[34px] cursor-pointer items-center gap-3 px-[18px] py-1.5 hover:bg-hover ${
        chosen ? "bg-selected" : ""
      }`}
      onClick={onOpen}
    >
      <Icon size={15} aria-hidden className="flex-none text-muted" />
      <span className="min-w-0 flex-1 truncate">{result.label}</span>
      <span className="flex-none text-xs text-muted">{result.note}</span>
    </div>
  );
}
