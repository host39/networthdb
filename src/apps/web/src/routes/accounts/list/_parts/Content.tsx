import defaultEmptyIllustration from "@web/assets/images/illustrations/empty.svg";
import { StatusView } from "@web/components/Layout/StatusView";
import type { Account } from "@web/utils/api/routes/accounts/types";
import type { ComponentType } from "react";

type AccountTileProps = {
  account: Account;
  linkToDetail?: boolean;
};

type AccountsListContentProps = {
  accounts: Account[];
  emptyTitle: string;
  emptyMessage: string;
  emptyIllustration?: string;
  Tile: ComponentType<AccountTileProps>;
  gridClassName?: string;
  listWrapperClassName?: string;
};

const DEFAULT_GRID_CLASS_NAME = "grid gap-4 sm:grid-cols-2 lg:grid-cols-3";
const DEFAULT_LIST_WRAPPER_CLASS_NAME = "mx-auto w-full max-w-4xl";

export function Content({
  accounts,
  emptyTitle,
  emptyMessage,
  emptyIllustration = defaultEmptyIllustration,
  Tile,
  gridClassName = DEFAULT_GRID_CLASS_NAME,
  listWrapperClassName = DEFAULT_LIST_WRAPPER_CLASS_NAME,
}: AccountsListContentProps) {
  if (accounts.length === 0) {
    return (
      <StatusView illustration={emptyIllustration} title={emptyTitle} message={emptyMessage} />
    );
  }

  return (
    <div className={listWrapperClassName}>
      <div className={gridClassName}>
        {accounts.map((account) => (
          <Tile key={account.id} account={account} />
        ))}
      </div>
    </div>
  );
}
