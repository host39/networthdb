import type { CardCatalog } from "@ndb/platform";
import { loadCardCatalogs } from "@ndb/platform/cards/server";

// The catalogs are files shipped with the app, so one load serves the life of the process.
let catalogs: Promise<Map<string, CardCatalog>> | undefined;
let titles: Promise<Map<string, string>> | undefined;

export function getCardCatalogs(): Promise<Map<string, CardCatalog>> {
  catalogs ??= loadCardCatalogs();
  return catalogs;
}

export function cardTitles(): Promise<Map<string, string>> {
  titles ??= getCardCatalogs().then(
    (loaded) =>
      new Map([...loaded.values()].map((catalog) => [catalog.registry_key, catalog.display_name]))
  );
  return titles;
}
