import {
  type ButtonHTMLAttributes,
  type ReactNode,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";

type PopoverProps = {
  /** What the button shows. */
  label: ReactNode;
  /** What the panel is. */
  name?: string;
  className?: string;
  /** What opens: a menu of commands and choices, or a small form. */
  kind?: "menu" | "dialog";
  panelClassName?: string;
  button?: ButtonHTMLAttributes<HTMLButtonElement> & { [data: `data-${string}`]: unknown };
  children: (close: () => void) => ReactNode;
};

const GAP = 6;
const EDGE = 12;

/** A button with a panel in the top layer, so no table or card cuts it off. */
export function Popover({
  label,
  name,
  className = "btn",
  kind = "menu",
  panelClassName = "",
  button,
  children,
}: PopoverProps) {
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const close = useCallback(() => setOpen(false), []);

  useLayoutEffect(() => {
    const [anchor, shown] = [trigger.current, panel.current];
    if (!open || !anchor || !shown) return;
    if (!shown.matches(":popover-open")) shown.showPopover();
    const place = () => {
      const at = anchor.getBoundingClientRect();
      const size = shown.getBoundingClientRect();
      const left = Math.min(at.left, window.innerWidth - size.width - EDGE);
      const below = at.bottom + GAP;
      const fits = below + size.height <= window.innerHeight - EDGE;
      const above = at.top - GAP - size.height;
      shown.style.left = `${Math.max(EDGE, left)}px`;
      const lowest = Math.max(EDGE, window.innerHeight - EDGE - size.height);
      shown.style.top = `${fits ? below : above < EDGE ? lowest : above}px`;
    };
    place();
    shown
      .querySelector<HTMLElement>("[aria-checked=true], [data-autofocus], button, a, input")
      ?.focus();
    window.addEventListener("resize", place);
    window.addEventListener("scroll", close, { passive: true });
    return () => {
      window.removeEventListener("resize", place);
      window.removeEventListener("scroll", close);
    };
  }, [open, close]);

  useEffect(() => {
    if (!open) return;
    const outside = (event: PointerEvent) => {
      const target = event.target as Node;
      if (!panel.current?.contains(target) && !trigger.current?.contains(target)) close();
    };
    document.addEventListener("pointerdown", outside);
    return () => document.removeEventListener("pointerdown", outside);
  }, [open, close]);

  const move = (step: number) => {
    const items = [...(panel.current?.querySelectorAll<HTMLElement>(".menu-item") ?? [])];
    const at = items.indexOf(document.activeElement as HTMLElement);
    items[(at + step + items.length) % items.length]?.focus();
  };

  return (
    <>
      <button
        type="button"
        ref={trigger}
        className={className}
        aria-haspopup={kind}
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        {...button}
      >
        {label}
      </button>
      {open && (
        // biome-ignore lint/a11y/noStaticElementInteractions: `kind` is its role
        // biome-ignore lint/a11y/useAriaPropsSupportedByRole: `kind` is its role
        <div
          ref={panel}
          popover="manual"
          role={kind}
          aria-label={name}
          className={`menu fixed inset-auto m-0 max-h-[min(560px,80dvh)] min-w-44 overflow-y-auto ${panelClassName}`}
          onKeyDown={(event) => {
            if (event.key === "Escape") {
              event.preventDefault();
              event.stopPropagation();
              close();
              trigger.current?.focus();
            } else if (kind === "menu" && event.key === "ArrowDown") {
              event.preventDefault();
              move(1);
            } else if (kind === "menu" && event.key === "ArrowUp") {
              event.preventDefault();
              move(-1);
            }
          }}
        >
          {children(close)}
        </div>
      )}
    </>
  );
}
