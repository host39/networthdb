import type { Choices } from "@web/components/Forms/choices";
import { type Option, type OptionGroup, Options, PickField } from "@web/components/Ui/Controls";
import { OWN_TYPES, typeName } from "@web/utils/accounts";
import { LONG_MONTHS, WEEKDAYS } from "@web/utils/dates";
import { type FieldName, fieldLabel, fieldsOf, type Step, SYSTEM_SIDES } from "@web/utils/rules";

const numbered = (names: string[]): Option[] =>
  names.map((label, index) => ({ value: String(index + 1), label }));

const ACCOUNT_TYPES = [...OWN_TYPES, "unknown", "revenue", "expense", "tumbler"] as const;

function optionsOf(
  name: FieldName,
  step: Step,
  choices: Choices
): (Option | OptionGroup)[] | undefined {
  switch (name) {
    case "weekday":
      return numbered(WEEKDAYS);
    case "month":
      return numbered(LONG_MONTHS);
    case "accountType":
      return (SYSTEM_SIDES[step.type] ?? ACCOUNT_TYPES).map((type) => ({
        value: type,
        label: typeName(type),
      }));
    case "accountId":
      return choices.own;
    case "categoryId":
      return choices.categories.map((category) => ({ value: category.id, label: category.name }));
    case "subcategoryId": {
      // In the action it belongs to the category before it; in a condition it stands alone.
      const shown = fieldsOf(step.type).includes("categoryId")
        ? choices.categories.filter((category) => category.id === step.fields.categoryId)
        : choices.categories;
      return shown
        .filter((category) => category.subcategories.length > 0)
        .map((category) => ({
          label: category.name,
          options: category.subcategories.map((child) => ({ value: child.id, label: child.name })),
        }));
    }
    case "tagId":
      return choices.tagOptions;
    default:
      return undefined;
  }
}

function inputProps(name: FieldName) {
  if (name === "date" || name === "from" || name === "to") return { type: "date" };
  if (name === "amount" || name === "min" || name === "max") {
    return { inputMode: "decimal" as const, placeholder: fieldLabel(name) };
  }
  return { placeholder: fieldLabel(name) };
}

/** The fields of one condition or action, side by side. */
export function StepFields({
  step,
  choices,
  onChange,
}: {
  step: Step;
  choices: Choices;
  onChange: (step: Step) => void;
}) {
  const set = (name: FieldName, value: string) =>
    onChange({
      ...step,
      fields: {
        ...step.fields,
        // Another category has other subcategories.
        ...(name === "categoryId" ? { subcategoryId: "" } : {}),
        [name]: value,
      },
    });
  return (
    <span className="flex min-w-0 flex-1 flex-wrap gap-2 [&>*]:min-w-32 [&>*]:flex-1">
      {fieldsOf(step.type).map((name) => {
        const value = step.fields[name] ?? "";
        if (name === "tagIds") {
          return (
            <PickField
              key={name}
              label="Tags"
              values={value ? value.split(",") : []}
              options={choices.tagOptions}
              onChange={(ids) => set(name, ids.join(","))}
            />
          );
        }
        const options = optionsOf(name, step, choices);
        return options ? (
          <select
            key={name}
            className="input"
            aria-label={fieldLabel(name)}
            value={value}
            onChange={(event) => set(name, event.target.value)}
          >
            <option value="">{`Choose ${fieldLabel(name)}`}</option>
            <Options options={options} />
          </select>
        ) : (
          <input
            key={name}
            className="input"
            aria-label={fieldLabel(name)}
            value={value}
            {...inputProps(name)}
            onChange={(event) => set(name, event.target.value)}
          />
        );
      })}
    </span>
  );
}
