import type { AriaAttributes, ReactNode } from "react";

type DangerButtonProps = {
  children: ReactNode;
  onClick?: () => void;
  disabled?: boolean;
  type?: "button" | "submit";
  variant?: "outline" | "solid";
  "aria-busy"?: AriaAttributes["aria-busy"];
  /** Needed when the visible text alone (e.g. "Remove") does not say what it acts on. */
  "aria-label"?: string;
};

export function DangerButton({
  children,
  onClick,
  disabled,
  type = "button",
  variant = "outline",
  "aria-busy": ariaBusy,
  "aria-label": ariaLabel,
}: DangerButtonProps) {
  return (
    <button
      type={type}
      onClick={onClick}
      disabled={disabled}
      aria-busy={ariaBusy}
      aria-label={ariaLabel}
      className={variant === "solid" ? "btn-danger-solid" : "btn-danger-outline"}
    >
      {children}
    </button>
  );
}
