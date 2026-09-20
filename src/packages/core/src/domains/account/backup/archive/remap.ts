import type { RuleAction, RuleExpression } from "@core/domains/account/rules/embedded/types";

export type BackupRemapMaps = {
  accountIdMap: Map<string, string>;
  categoryIdMap: Map<string, string>;
  tagIdMap: Map<string, string>;
  importIdMap: Map<string, string>;
};

// An id the backup does not define must never be kept as-is: in a crafted archive it could name
// another user's row. A fresh id matches nothing, like any stale reference.
function remapRequiredId(map: Map<string, string>, id: string): string {
  return map.get(id) ?? crypto.randomUUID();
}

function remapOptionalCategoryId(map: Map<string, string>, id: string | null): string | null {
  if (id === null) {
    return null;
  }
  return map.get(id) ?? null;
}

function remapTagIdList(map: Map<string, string>, ids: string[]): string[] {
  return ids.map((id) => map.get(id)).filter((id): id is string => id !== undefined);
}

export function remapWhen(expression: RuleExpression, maps: BackupRemapMaps): RuleExpression {
  if ("op" in expression) {
    return {
      op: expression.op,
      items: expression.items.map((item) => remapWhen(item, maps)),
    };
  }
  switch (expression.type) {
    case "source_account_is":
    case "source_account_is_not":
    case "destination_account_is":
    case "destination_account_is_not":
    case "either_account_is":
    case "either_account_is_not":
      return { ...expression, accountId: remapRequiredId(maps.accountIdMap, expression.accountId) };
    case "category_is":
    case "category_is_not":
      return {
        ...expression,
        categoryId: remapRequiredId(maps.categoryIdMap, expression.categoryId),
      };
    case "subcategory_is":
    case "subcategory_is_not":
      return {
        ...expression,
        subcategoryId: remapRequiredId(maps.categoryIdMap, expression.subcategoryId),
      };
    case "tag_is":
    case "tag_is_not":
      return { ...expression, tagId: remapRequiredId(maps.tagIdMap, expression.tagId) };
    case "import_id_is":
      return { ...expression, importId: remapRequiredId(maps.importIdMap, expression.importId) };
    default:
      return expression;
  }
}

export function remapActions(actions: RuleAction[], maps: BackupRemapMaps): RuleAction[] {
  return actions.map((action) => {
    switch (action.type) {
      case "set_category":
        return {
          ...action,
          categoryId: remapRequiredId(maps.categoryIdMap, action.categoryId),
          subcategoryId: remapOptionalCategoryId(maps.categoryIdMap, action.subcategoryId),
        };
      case "add_tag":
      case "remove_tag":
        return { ...action, tagId: remapRequiredId(maps.tagIdMap, action.tagId) };
      case "set_tags":
        return { ...action, tagIds: remapTagIdList(maps.tagIdMap, action.tagIds) };
      case "set_source_account":
      case "set_destination_account":
        return { ...action, accountId: remapRequiredId(maps.accountIdMap, action.accountId) };
      default:
        return action;
    }
  });
}
