import type { AccountDetails, AccountType, CreateAccountRequest } from "@networthdb/contracts";
import { useQuery } from "@tanstack/react-query";
import { banksQuery } from "@web/api/queries";
import { ChipsField, Field, SelectField, TextField } from "@web/components/Ui/Controls";
import { bankName, hasStatements, OWN_TYPES, typeName, variantName } from "@web/utils/accounts";
import { today } from "@web/utils/dates";
import { useState } from "react";
import { LuEye, LuEyeOff, LuPlus, LuX } from "react-icons/lu";

export type AccountFormValues = {
  accountType: AccountType;
  bank: string;
  variant: string;
  accountNumber: string;
  openingDate: string;
  closingDate: string;
  passwords: { key: number; value: string }[];
  subjects: string[];
  bodyContains: string[];
  fromAddresses: string[];
  textContains: string[];
  textNotContains: string[];
};

export function accountValues(account?: AccountDetails): AccountFormValues {
  return {
    accountType: account?.accountType ?? "bank",
    bank: account?.bank ?? "",
    variant: account?.variant ?? "",
    accountNumber: account?.accountNumber ?? "",
    openingDate: account?.openingDate ?? "",
    closingDate: account?.closingDate ?? "",
    passwords: (account?.passwords ?? []).map((value, key) => ({ key, value })),
    subjects: account?.mail?.subjects ?? [],
    bodyContains: account?.mail?.bodyContains ?? [],
    fromAddresses: account?.mail?.fromAddresses ?? [],
    textContains: account?.statement?.textContains ?? [],
    textNotContains: account?.statement?.textNotContains ?? [],
  };
}

/** What both saving calls take, or what is still wrong with the form. */
export function accountRequest(values: AccountFormValues): CreateAccountRequest | string {
  if (!values.bank.trim()) return "Choose a bank or enter its name.";
  if (!values.openingDate) return "Enter the opening date.";
  if (values.closingDate && values.closingDate < values.openingDate) {
    return "The closing date is before the opening date.";
  }
  const { subjects, bodyContains, fromAddresses, textContains, textNotContains } = values;
  const mail = { subjects, bodyContains, fromAddresses };
  const statement = { textContains, textNotContains };
  const filled = (rules: Record<string, string[]>) =>
    Object.values(rules).some((words) => words.length > 0);
  return {
    accountType: values.accountType,
    bank: values.bank.trim(),
    variant: values.variant.trim() || undefined,
    accountNumber: values.accountNumber.replace(/\s/g, ""),
    openingDate: values.openingDate,
    closingDate: values.closingDate || undefined,
    passwords: values.passwords.map(({ value }) => value).filter(Boolean),
    mail: filled(mail) ? mail : undefined,
    statement: filled(statement) ? statement : undefined,
  };
}

const OTHER = "other";

export function AccountForm({
  values,
  onChange,
}: {
  values: AccountFormValues;
  onChange: (values: AccountFormValues) => void;
}) {
  const { data: banks = [] } = useQuery(banksQuery);
  const set = (patch: Partial<AccountFormValues>) => onChange({ ...values, ...patch });
  const card = values.accountType === "credit_card";
  // Of some banks, only the statements of accounts can be read.
  const offered = banks
    .filter(({ variants }) => !card || variants.length > 0)
    .sort((left, right) => bankName(left.bank).localeCompare(bankName(right.bank)));
  const known = offered.find((bank) => bank.bank === values.bank);
  const [picked, setPicked] = useState(false);
  // The banks can arrive after the form.
  const other = picked || (!!values.bank && banks.length > 0 && !known);
  const variants = (known?.variants ?? []).filter((variant) => variant !== "default");

  return (
    <div className="form-grid">
      <SelectField
        label="Account Type"
        value={values.accountType}
        options={OWN_TYPES.map((type) => ({ value: type, label: typeName(type) }))}
        onChange={(type) => set({ accountType: type as AccountType, variant: "" })}
      />
      <SelectField
        label="Bank"
        value={other ? OTHER : values.bank}
        options={[
          { value: "", label: "Choose a Bank" },
          ...offered.map(({ bank }) => ({ value: bank, label: bankName(bank) })),
          { value: OTHER, label: "Another Bank or Broker" },
        ]}
        onChange={(bank) => {
          setPicked(bank === OTHER);
          set({ bank: bank === OTHER ? "" : bank, variant: "" });
        }}
      />
      {other && (
        <TextField
          label="Name"
          hint={card ? "Statements of this bank cannot be read" : undefined}
          value={values.bank}
          onChange={(bank) => {
            setPicked(true);
            set({ bank });
          }}
        />
      )}
      {card && variants.length > 0 ? (
        <SelectField
          label="Card"
          value={values.variant}
          options={[
            { value: "", label: "Any Other Card" },
            ...variants.map((variant) => ({ value: variant, label: variantName(variant) })),
          ]}
          onChange={(variant) => set({ variant })}
        />
      ) : (
        <TextField
          label={card ? "Card" : "Name of the Account"}
          hint={card ? undefined : "Such as Savings or Salary. Optional"}
          value={values.variant}
          onChange={(variant) => set({ variant })}
        />
      )}
      <TextField
        label="Account Number"
        inputMode="numeric"
        autoComplete="off"
        value={values.accountNumber}
        onChange={(accountNumber) => set({ accountNumber })}
      />
      <TextField
        label="Opening Date"
        type="date"
        max={today()}
        value={values.openingDate}
        onChange={(openingDate) => set({ openingDate })}
      />
      <TextField
        label="Closing Date"
        type="date"
        min={values.openingDate}
        value={values.closingDate}
        onChange={(closingDate) => set({ closingDate })}
      />
      {hasStatements(values.accountType) && <StatementFields values={values} set={set} />}
    </div>
  );
}

function StatementFields({
  values,
  set,
}: {
  values: AccountFormValues;
  set: (patch: Partial<AccountFormValues>) => void;
}) {
  return (
    <>
      <Passwords passwords={values.passwords} onChange={(passwords) => set({ passwords })} />
      <Heading title="Statement Rules" note="Needed only when two accounts get the same mails" />
      <ChipsField
        label="Text Contains"
        values={values.textContains}
        onChange={(textContains) => set({ textContains })}
      />
      <ChipsField
        label="Text Does Not Contain"
        values={values.textNotContains}
        onChange={(textNotContains) => set({ textNotContains })}
      />
      <Heading title="Email Rules" note="Empty ones follow the bank's usual mails" />
      <div className="grid gap-3 sm:col-span-2 sm:grid-cols-3">
        <ChipsField
          label="Subjects"
          values={values.subjects}
          onChange={(subjects) => set({ subjects })}
        />
        <ChipsField
          label="Body Contains"
          values={values.bodyContains}
          onChange={(bodyContains) => set({ bodyContains })}
        />
        <ChipsField
          label="From Addresses"
          values={values.fromAddresses}
          onChange={(fromAddresses) => set({ fromAddresses })}
        />
      </div>
    </>
  );
}

function Heading({ title, note }: { title: string; note: string }) {
  return (
    <div className="mt-1 sm:col-span-2">
      <h3 className="section-label font-sans">{title}</h3>
      <p className="text-xs text-muted">{note}</p>
    </div>
  );
}

function Passwords({
  passwords,
  onChange,
}: {
  passwords: AccountFormValues["passwords"];
  onChange: (passwords: AccountFormValues["passwords"]) => void;
}) {
  const [shown, setShown] = useState(false);
  const next = Math.max(-1, ...passwords.map(({ key }) => key)) + 1;
  return (
    <div className="flex flex-col gap-2 sm:col-span-2">
      <div className="mt-1 flex items-center justify-between">
        <h3 className="section-label font-sans">Statement Passwords</h3>
        {passwords.length > 0 && (
          <button type="button" className="btn btn-bare btn-small" onClick={() => setShown(!shown)}>
            {shown ? <LuEyeOff size={14} aria-hidden /> : <LuEye size={14} aria-hidden />}
            {shown ? "Hide" : "Show"}
          </button>
        )}
      </div>
      {passwords.map((password, index) => (
        <div key={password.key} className="flex items-end gap-2">
          <Field label={`Password ${index + 1}`} className="flex-1">
            <input
              className="input"
              type={shown ? "text" : "password"}
              autoComplete="off"
              value={password.value}
              onChange={(event) =>
                onChange(
                  passwords.map((other) =>
                    other.key === password.key ? { ...other, value: event.target.value } : other
                  )
                )
              }
            />
          </Field>
          <button
            type="button"
            className="btn btn-icon"
            aria-label={`Remove password ${index + 1}`}
            onClick={() => onChange(passwords.filter((other) => other.key !== password.key))}
          >
            <LuX size={14} aria-hidden />
          </button>
        </div>
      ))}
      <button
        type="button"
        className="btn btn-small self-start"
        onClick={() => onChange([...passwords, { key: next, value: "" }])}
      >
        <LuPlus size={13} aria-hidden />
        Add Password
      </button>
    </div>
  );
}
