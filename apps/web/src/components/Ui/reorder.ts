import { type DragEvent, type KeyboardEvent, useState } from "react";

export function moved(ids: string[], id: string, to: number): string[] {
  const rest = ids.filter((other) => other !== id);
  rest.splice(Math.max(0, to), 0, id);
  return rest;
}

/**
 * Rows a person can put in another order by dragging their handle, or with the arrow keys while
 * the handle has focus.
 */
export function useReorder(ids: string[], onOrder: (ids: string[]) => void) {
  const [dragged, setDragged] = useState<string | null>(null);
  const [over, setOver] = useState<string | null>(null);
  const end = () => {
    setDragged(null);
    setOver(null);
  };
  const row = (id: string) => ({
    "data-over": over === id && dragged !== id ? true : undefined,
    onDragOver: (event: DragEvent) => {
      if (!dragged) return;
      event.preventDefault();
      setOver(id);
    },
    onDrop: (event: DragEvent) => {
      if (!dragged) return;
      event.preventDefault();
      if (dragged !== id) onOrder(moved(ids, dragged, ids.indexOf(id)));
      end();
    },
  });
  const handle = (id: string, name: string) => ({
    type: "button" as const,
    className: "flex-none cursor-grab px-1 py-2 text-muted",
    "aria-label": `Move ${name}`,
    title: "Drag, or press the up and down arrow keys",
    draggable: true,
    onDragStart: (event: DragEvent) => {
      event.dataTransfer.effectAllowed = "move";
      setDragged(id);
    },
    onDragEnd: end,
    onKeyDown: (event: KeyboardEvent) => {
      if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
      event.preventDefault();
      const to = ids.indexOf(id) + (event.key === "ArrowUp" ? -1 : 1);
      if (to >= 0 && to < ids.length) onOrder(moved(ids, id, to));
    },
  });
  return { row, handle };
}
