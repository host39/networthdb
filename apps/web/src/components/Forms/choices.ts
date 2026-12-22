import type { AccountType, Category } from "@networthdb/contracts";
import { useQuery } from "@tanstack/react-query";
import { accountsQuery, categoriesQuery, systemAccountsQuery, tagsQuery } from "@web/api/queries";
import type { Option, OptionGroup } from "@web/components/Ui/Controls";
import type { Choice } from "@web/components/Ui/FilterChip";
import { accountName, OWN_TYPES, typeGroup } from "@web/utils/accounts";
import { useMemo } from "react";

const byName = (a: { name: string }, b: { name: string }) => a.name.localeCompare(b.name);

/** Categories in order, each with its subcategories. */
export function categoryTree(categories: Category[]) {
  return categories
    .filter((category) => category.parentId === null)
    .sort(byName)
    .map((category) => ({
      ...category,
      subcategories: categories.filter((child) => child.parentId === category.id).sort(byName),
    }));
}

const SPENDING: AccountType[] = ["unknown", "expense", "tumbler"];
const INCOME: AccountType[] = ["unknown", "revenue", "tumbler"];

/** The lists that forms and filters choose from. */
export function useChoices() {
  const { data: accounts = [] } = useQuery(accountsQuery);
  const { data: system = [] } = useQuery(systemAccountsQuery);
  const { data: categories = [] } = useQuery(categoriesQuery);
  const { data: tags = [] } = useQuery(tagsQuery);

  return useMemo(() => {
    const own: OptionGroup[] = OWN_TYPES.map((type) => ({
      label: typeGroup(type),
      options: accounts
        .filter((account) => account.accountType === type)
        .map((account) => ({ value: account.id, label: accountName(account) })),
    })).filter((group) => group.options.length > 0);
    const systems = (types: AccountType[]): OptionGroup => ({
      label: "Outside Your Accounts",
      options: types.flatMap((type) =>
        system
          .filter((account) => account.accountType === type)
          .map((account) => ({ value: account.id, label: accountName(account) }))
      ),
    });
    const tree = categoryTree(categories);
    const labels = new Map<string, string>([
      ...accounts.map((account) => [account.id, accountName(account)] as const),
      ...system.map((account) => [account.id, accountName(account)] as const),
      ...tags.map((tag) => [tag.id, tag.name] as const),
      ...tree.flatMap((category) => [
        [category.id, category.name] as const,
        ...category.subcategories.map(
          (child) => [child.id, `${category.name} › ${child.name}`] as const
        ),
      ]),
    ]);
    return {
      accounts,
      system,
      categories: tree,
      tags: [...tags].sort(byName),
      own,
      /** Where money can come from, and where it can go. */
      sources: [systems(INCOME), ...own],
      destinations: [systems(SPENDING), ...own],
      tagOptions: [...tags].sort(byName).map((tag): Option => ({ value: tag.id, label: tag.name })),
      name: (id: string) => labels.get(id) ?? "Deleted",
      systemId: (type: AccountType) =>
        system.find((account) => account.accountType === type)?.id ?? "",
    };
  }, [accounts, system, categories, tags]);
}

export type Choices = ReturnType<typeof useChoices>;

const ANY = { value: "", label: "Any" };

/** Subcategories are listed under their category; a value is `category` or `category/subcategory`. */
export function categoryFilter({ categories }: Choices): Choice<string>[] {
  return [
    ANY,
    ...categories.flatMap((category) => [
      { value: category.id, label: category.name },
      ...category.subcategories.map((child) => ({
        value: `${category.id}/${child.id}`,
        label: child.name,
        nested: true,
      })),
    ]),
  ];
}

export function tagFilter({ tags }: Choices): Choice<string>[] {
  return [ANY, ...tags.map((tag) => ({ value: tag.id, label: tag.name }))];
}

export function counterpartFilter(
  { accounts, system }: Choices,
  except?: string
): Choice<string>[] {
  return [
    ANY,
    ...[...system, ...accounts]
      .filter((account) => account.id !== except)
      .map((account) => ({ value: account.id, label: accountName(account) })),
  ];
}
