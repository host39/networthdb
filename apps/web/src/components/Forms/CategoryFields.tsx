import type { Choices } from "@web/components/Forms/choices";
import { SelectField } from "@web/components/Ui/Controls";

export type CategoryValue = { categoryId: string; subcategoryId: string };

export const NO_CATEGORY: CategoryValue = { categoryId: "", subcategoryId: "" };

/** A category and one of its subcategories. */
export function CategoryFields({
  choices,
  value,
  empty = "None",
  onChange,
}: {
  choices: Choices;
  value: CategoryValue;
  /** What no category means here. */
  empty?: string;
  onChange: (value: CategoryValue) => void;
}) {
  const category = choices.categories.find((known) => known.id === value.categoryId);
  return (
    <>
      <SelectField
        label="Category"
        value={value.categoryId}
        options={[
          { value: "", label: empty },
          ...choices.categories.map((known) => ({ value: known.id, label: known.name })),
        ]}
        onChange={(categoryId) => onChange({ categoryId, subcategoryId: "" })}
      />
      <SelectField
        label="Subcategory"
        value={value.subcategoryId}
        disabled={!category || category.subcategories.length === 0}
        options={[
          { value: "", label: empty },
          ...(category?.subcategories ?? []).map((child) => ({
            value: child.id,
            label: child.name,
          })),
        ]}
        onChange={(subcategoryId) => onChange({ ...value, subcategoryId })}
      />
    </>
  );
}
