import { Dialog } from "@web/components/Ui/Dialog";
import { Fragment } from "react";

const SHORTCUTS = [
  ["Search", "Ctrl K"],
  ["Open Help", "Shift ?"],
  ["Go to Home", "G then H"],
  ["Go to Accounts", "G then A"],
  ["Go to Rules", "G then R"],
  ["Change Active Period", "P"],
  ["Add Transaction", "N"],
  ["Focus Search on a Page", "/"],
  ["Select the Focused Row", "X"],
  ["Bulk Edit Selected Rows", "E"],
] as const;

const WORDS = [
  [
    "Unknown",
    "Where imported transactions start. Move them to Revenue, Expense or Tumbler, or point them at one of your accounts.",
  ],
  ["Revenue", "Where your income comes from."],
  ["Expense", "Where your spending goes."],
  ["Tumbler", "Cash and money you don't track further, like ATM withdrawals."],
  [
    "Transfer",
    "A movement between two of your own accounts. It never counts as income or spending.",
  ],
  [
    "Active Period",
    "One date range used by Home and every ledger. Balances on Accounts stay as of today.",
  ],
] as const;

export function HelpDialog({ onClose }: { onClose: () => void }) {
  return (
    <Dialog
      title="Help"
      width="large"
      onClose={onClose}
      foot={
        <button type="button" className="btn btn-primary" onClick={onClose} data-autofocus>
          Done
        </button>
      }
    >
      <div className="grid gap-x-6 gap-y-5 md:grid-cols-[5fr_7fr]">
        <section className="hidden md:block">
          <h3 className="section-label mb-1 font-sans">Keyboard Shortcuts</h3>
          {SHORTCUTS.map(([action, keys]) => (
            <div key={action} className="data-row">
              <span>{action}</span>
              <kbd>{keys}</kbd>
            </div>
          ))}
        </section>
        <section>
          <h3 className="section-label mb-1 font-sans">Words NetworthDB Uses</h3>
          <dl className="grid grid-cols-[108px_1fr] text-[13px]">
            {WORDS.map(([word, meaning]) => (
              <Fragment key={word}>
                <dt className="border-t border-line-soft py-2 font-semibold">{word}</dt>
                <dd className="border-t border-line-soft py-2">{meaning}</dd>
              </Fragment>
            ))}
          </dl>
        </section>
      </div>
    </Dialog>
  );
}
