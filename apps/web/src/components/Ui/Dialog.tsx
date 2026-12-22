import { type FormEvent, type ReactNode, useEffect, useRef } from "react";
import { LuX } from "react-icons/lu";

type DialogProps = {
  title: string;
  subtitle?: string;
  /** Escape, the close button and a press outside call it. */
  onClose: () => void;
  /** Makes the whole dialog a form. */
  onSubmit?: () => void;
  /** Buttons of the bottom bar. */
  foot?: ReactNode;
  width?: "small" | "medium" | "large";
  children: ReactNode;
};

const WIDTHS = {
  small: "md:max-w-[460px]",
  medium: "md:max-w-[600px]",
  large: "md:max-w-[860px]",
};

/**
 * A modal over the page, and a bottom sheet on a phone. Mount it to open it: the browser keeps
 * focus inside and gives it back afterwards.
 */
export function Dialog({
  title,
  subtitle,
  onClose,
  onSubmit,
  foot,
  width = "medium",
  children,
}: DialogProps) {
  const dialog = useRef<HTMLDialogElement>(null);
  const pressed = useRef<EventTarget | null>(null);

  useEffect(() => {
    const element = dialog.current;
    if (!element || element.open) return;
    element.showModal();
    element.querySelector<HTMLElement>("[data-autofocus]")?.focus();
    return () => element.close();
  }, []);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    // A dialog opened from this one is inside its form for React.
    event.stopPropagation();
    onSubmit?.();
  };
  const body = (
    <>
      <header className="flex items-start justify-between gap-3 border-b border-line-soft py-3.5 pr-3.5 pl-5">
        <div className="min-w-0">
          <h2 className="text-xl leading-snug">{title}</h2>
          {subtitle && <p className="text-muted">{subtitle}</p>}
        </div>
        <button
          type="button"
          className="btn btn-bare btn-icon"
          aria-label="Close"
          onClick={onClose}
        >
          <LuX size={17} aria-hidden />
        </button>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">{children}</div>
      {foot && <footer className="dialog-foot">{foot}</footer>}
    </>
  );
  const layout = "flex max-h-[inherit] flex-col";

  return (
    // biome-ignore lint/a11y/useKeyWithClickEvents: a press outside is the pointer's way; keyboards use Escape
    <dialog
      ref={dialog}
      aria-label={title}
      className={`dialog ${WIDTHS[width]}`}
      onCancel={(event) => {
        event.preventDefault();
        event.stopPropagation();
        onClose();
      }}
      onPointerDown={(event) => {
        pressed.current = event.target;
      }}
      onClick={(event) => {
        event.stopPropagation();
        if (event.target === dialog.current && pressed.current === dialog.current) onClose();
      }}
    >
      {onSubmit ? (
        <form className={layout} onSubmit={submit} noValidate>
          {body}
        </form>
      ) : (
        <div className={layout}>{body}</div>
      )}
    </dialog>
  );
}
