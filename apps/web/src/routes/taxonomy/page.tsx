import type { Category, Tag } from "@networthdb/contracts";
import { useQuery } from "@tanstack/react-query";
import {
  createCategory,
  createTag,
  deleteCategory,
  deleteTag,
  renameCategory,
  renameTag,
} from "@web/api/books";
import { categoriesQuery, tagsQuery, useWrite } from "@web/api/queries";
import { categoryTree } from "@web/components/Forms/choices";
import { ConfirmDialog } from "@web/components/Ui/ConfirmDialog";
import { NameDialog } from "@web/components/Ui/NameDialog";
import { Loaded, Page } from "@web/components/Ui/Page";
import { count } from "@web/utils/count";
import { type ReactNode, useState } from "react";
import { LuChevronDown, LuChevronRight, LuPencil, LuPlus, LuTrash2 } from "react-icons/lu";

type Opened =
  | { kind: "add-category"; parent?: Category }
  | { kind: "rename-category"; category: Category }
  | { kind: "delete-category"; category: Category }
  | { kind: "add-tag" }
  | { kind: "rename-tag"; tag: Tag }
  | { kind: "delete-tag"; tag: Tag };

export default function TaxonomyPage() {
  const [opened, setOpened] = useState<Opened | null>(null);
  return (
    <Page title="Categories & Tags">
      <div className="grid items-start gap-3 md:gap-3.5 lg:grid-cols-[1.4fr_1fr]">
        <Categories onOpen={setOpened} />
        <Tags onOpen={setOpened} />
      </div>
      {opened && <OpenedDialog opened={opened} onClose={() => setOpened(null)} />}
    </Page>
  );
}

function Panel({
  title,
  word,
  onWord,
  add,
  onAdd,
  children,
}: {
  title: string;
  word: string;
  onWord: (word: string) => void;
  add: string;
  onAdd: () => void;
  children: ReactNode;
}) {
  return (
    <section className="card" aria-label={title}>
      <header className="flex flex-wrap items-center gap-2 px-3.5 py-3">
        <h2 className="card-heading mr-auto">{title}</h2>
        <input
          type="search"
          className="input order-last sm:order-none sm:w-[210px]"
          aria-label={`Search ${title}`}
          placeholder={`Search ${title}`}
          value={word}
          onChange={(event) => onWord(event.target.value)}
        />
        <button type="button" className="btn btn-primary" onClick={onAdd}>
          <LuPlus size={13} aria-hidden />
          {add}
        </button>
      </header>
      {children}
    </section>
  );
}

function IconButton({
  label,
  onClick,
  children,
}: {
  label: string;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      className="btn btn-bare btn-icon btn-small"
      aria-label={label}
      title={label}
      onClick={onClick}
    >
      {children}
    </button>
  );
}

const includes = (name: string, word: string) =>
  name.toLowerCase().includes(word.trim().toLowerCase());

function Categories({ onOpen }: { onOpen: (opened: Opened) => void }) {
  const categories = useQuery(categoriesQuery);
  const [word, setWord] = useState("");
  const [open, setOpen] = useState<string[]>([]);
  const searching = word.trim() !== "";
  const tree = categoryTree(categories.data ?? [])
    .map((category) => ({
      ...category,
      shown: includes(category.name, word)
        ? category.subcategories
        : category.subcategories.filter((child) => includes(child.name, word)),
    }))
    .filter((category) => includes(category.name, word) || category.shown.length > 0);
  return (
    <Panel
      title="Categories"
      word={word}
      onWord={setWord}
      add="New Category"
      onAdd={() => onOpen({ kind: "add-category" })}
    >
      <Loaded queries={[categories]}>
        {() => (
          <ul>
            {tree.length === 0 && <Nothing word={word} />}
            {tree.map((category) => {
              const isOpen = searching || open.includes(category.id);
              return (
                <li key={category.id} className="border-t border-line-soft">
                  <div
                    className={`flex min-h-11 items-center gap-2 px-3 ${isOpen ? "bg-surface-2" : ""}`}
                  >
                    <button
                      type="button"
                      className="flex min-w-0 flex-1 items-center gap-2 py-2 text-left font-semibold"
                      aria-expanded={isOpen}
                      onClick={() =>
                        setOpen(
                          isOpen ? open.filter((id) => id !== category.id) : [...open, category.id]
                        )
                      }
                    >
                      {isOpen ? (
                        <LuChevronDown size={14} aria-hidden />
                      ) : (
                        <LuChevronRight size={14} aria-hidden />
                      )}
                      <span className="truncate">{category.name}</span>
                    </button>
                    <span className="hidden text-xs text-muted sm:inline">
                      {count(category.subcategories.length, "Subcategory", "Subcategories")}
                    </span>
                    <IconButton
                      label={`Add a subcategory to ${category.name}`}
                      onClick={() => onOpen({ kind: "add-category", parent: category })}
                    >
                      <LuPlus size={14} aria-hidden />
                    </IconButton>
                    <CategoryButtons category={category} onOpen={onOpen} />
                  </div>
                  {isOpen && (
                    <ul>
                      {category.shown.map((child) => (
                        <li
                          key={child.id}
                          className="flex min-h-[39px] items-center gap-2 border-t border-line-soft pr-3 pl-10"
                        >
                          <span className="min-w-0 flex-1 truncate">{child.name}</span>
                          <CategoryButtons category={child} onOpen={onOpen} />
                        </li>
                      ))}
                    </ul>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </Loaded>
    </Panel>
  );
}

function CategoryButtons({
  category,
  onOpen,
}: {
  category: Category;
  onOpen: (opened: Opened) => void;
}) {
  return (
    <>
      <IconButton
        label={`Rename ${category.name}`}
        onClick={() => onOpen({ kind: "rename-category", category })}
      >
        <LuPencil size={13} aria-hidden />
      </IconButton>
      <IconButton
        label={`Delete ${category.name}`}
        onClick={() => onOpen({ kind: "delete-category", category })}
      >
        <LuTrash2 size={13} aria-hidden />
      </IconButton>
    </>
  );
}

function Nothing({ word }: { word: string }) {
  return (
    <li className="border-t border-line-soft px-4 py-6 text-center text-muted">
      {word.trim() ? "Nothing Found" : "None Yet"}
    </li>
  );
}

function Tags({ onOpen }: { onOpen: (opened: Opened) => void }) {
  const tags = useQuery(tagsQuery);
  const [word, setWord] = useState("");
  const shown = [...(tags.data ?? [])]
    .filter((tag) => includes(tag.name, word))
    .sort((a, b) => a.name.localeCompare(b.name));
  return (
    <Panel
      title="Tags"
      word={word}
      onWord={setWord}
      add="New Tag"
      onAdd={() => onOpen({ kind: "add-tag" })}
    >
      <Loaded queries={[tags]}>
        {() => (
          <ul>
            {shown.length === 0 && <Nothing word={word} />}
            {shown.map((tag) => (
              <li
                key={tag.id}
                className="flex min-h-11 items-center gap-2 border-t border-line-soft px-3"
              >
                <span className="min-w-0 flex-1">
                  <span className="pill max-w-full truncate">{tag.name}</span>
                </span>
                <IconButton
                  label={`Rename ${tag.name}`}
                  onClick={() => onOpen({ kind: "rename-tag", tag })}
                >
                  <LuPencil size={13} aria-hidden />
                </IconButton>
                <IconButton
                  label={`Delete ${tag.name}`}
                  onClick={() => onOpen({ kind: "delete-tag", tag })}
                >
                  <LuTrash2 size={13} aria-hidden />
                </IconButton>
              </li>
            ))}
          </ul>
        )}
      </Loaded>
    </Panel>
  );
}

function OpenedDialog({ opened, onClose }: { opened: Opened; onClose: () => void }) {
  const write = useWrite((change: () => Promise<unknown>) => change(), { quiet: true });
  const save = (change: (name: string) => Promise<unknown>) => (name: string) =>
    write.mutateAsync(() => change(name));
  switch (opened.kind) {
    case "add-category":
      return (
        <NameDialog
          title={opened.parent ? `New Subcategory of ${opened.parent.name}` : "New Category"}
          onSave={save((name) => createCategory(name, opened.parent?.id))}
          onClose={onClose}
        />
      );
    case "rename-category":
      return (
        <NameDialog
          title="Rename Category"
          value={opened.category.name}
          onSave={save((name) => renameCategory(opened.category.id, name))}
          onClose={onClose}
        />
      );
    case "add-tag":
      return <NameDialog title="New Tag" onSave={save(createTag)} onClose={onClose} />;
    case "rename-tag":
      return (
        <NameDialog
          title="Rename Tag"
          value={opened.tag.name}
          onSave={save((name) => renameTag(opened.tag.id, name))}
          onClose={onClose}
        />
      );
    case "delete-category":
      return (
        <ConfirmDialog
          title={`Delete ${opened.category.name}?`}
          action="Delete Category"
          onConfirm={() => write.mutateAsync(() => deleteCategory(opened.category.id))}
          onClose={onClose}
        >
          {opened.category.parentId === null && "Its subcategories go with it. "}
          Its transactions stay and lose the category. Rules that set it stop doing so.
        </ConfirmDialog>
      );
    case "delete-tag":
      return (
        <ConfirmDialog
          title={`Delete ${opened.tag.name}?`}
          action="Delete Tag"
          onConfirm={() => write.mutateAsync(() => deleteTag(opened.tag.id))}
          onClose={onClose}
        >
          Its transactions stay and lose the tag.
        </ConfirmDialog>
      );
  }
}
