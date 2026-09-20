import { ActivePeriodPicker } from "@web/components/Layout/ActivePeriodPicker";
import { useActivePeriod } from "@web/contexts/ActivePeriod/Context";
import { activePeriodRangeLabel } from "@web/utils/active-period";
import { useEffect, useId, useRef, useState } from "react";
import { LuCalendarRange, LuEllipsisVertical } from "react-icons/lu";

export function SidebarUserMenu({
  displayName,
  collapsed,
  onLogout,
  onOpenSettings,
}: {
  displayName: string;
  collapsed: boolean;
  onLogout: () => Promise<void>;
  onOpenSettings: () => void;
}) {
  const { label, unbounded, from, to } = useActivePeriod();
  const [accountMenuOpen, setAccountMenuOpen] = useState(false);
  const [periodPickerOpen, setPeriodPickerOpen] = useState(false);
  const footerRef = useRef<HTMLDivElement>(null);
  const periodAnchorRef = useRef<HTMLDivElement>(null);
  const accountMenuRef = useRef<HTMLDivElement>(null);
  const accountMenuId = useId();
  const sidebarRangeLabel = unbounded ? "" : activePeriodRangeLabel(from, to, { compact: true });
  const periodCaption = unbounded || !sidebarRangeLabel ? label : `${label} · ${sidebarRangeLabel}`;

  useEffect(() => {
    if (!accountMenuOpen) {
      return;
    }

    function handlePointerDown(event: MouseEvent) {
      if (accountMenuRef.current && !accountMenuRef.current.contains(event.target as Node)) {
        setAccountMenuOpen(false);
      }
    }

    function handleKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        setAccountMenuOpen(false);
      }
    }

    document.addEventListener("mousedown", handlePointerDown);
    document.addEventListener("keydown", handleKeyDown);
    return () => {
      document.removeEventListener("mousedown", handlePointerDown);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [accountMenuOpen]);

  return (
    <div ref={footerRef} className="relative">
      {collapsed ? (
        <div className="flex flex-col items-center gap-2">
          <div ref={periodAnchorRef} className="relative">
            <button
              type="button"
              aria-label="Active Period"
              aria-expanded={periodPickerOpen}
              title={periodCaption}
              onClick={() => {
                setAccountMenuOpen(false);
                setPeriodPickerOpen((current) => !current);
              }}
              className="flex size-7 items-center justify-center rounded-sm text-slate-400 transition hover:bg-slate-100 hover:text-slate-600"
            >
              <LuCalendarRange className="size-4" strokeWidth={1.5} aria-hidden />
            </button>
            <ActivePeriodPicker
              open={periodPickerOpen}
              onClose={() => setPeriodPickerOpen(false)}
              anchorRef={periodAnchorRef}
              collapsed={collapsed}
            />
          </div>
          <div ref={accountMenuRef} className="relative">
            <button
              type="button"
              aria-label="Account Menu"
              aria-expanded={accountMenuOpen}
              aria-haspopup="menu"
              aria-controls={accountMenuOpen ? accountMenuId : undefined}
              title={displayName}
              onClick={() => {
                setPeriodPickerOpen(false);
                setAccountMenuOpen((current) => !current);
              }}
              className="flex size-7 items-center justify-center rounded-sm text-slate-400 transition hover:bg-slate-100 hover:text-slate-600"
            >
              <LuEllipsisVertical className="size-4" strokeWidth={1.5} aria-hidden />
            </button>
            {accountMenuOpen ? (
              <div
                id={accountMenuId}
                role="menu"
                aria-label="Account Menu"
                className="absolute bottom-full left-0 z-10 mb-1 min-w-36 rounded-sm border border-slate-200 bg-white py-1 shadow-lg"
              >
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setAccountMenuOpen(false);
                    onOpenSettings();
                  }}
                  className="flex w-full px-3 py-2 text-left text-sm text-slate-700 transition hover:bg-blue-50 hover:text-blue-600"
                >
                  Settings
                </button>
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setAccountMenuOpen(false);
                    void onLogout();
                  }}
                  className="flex w-full px-3 py-2 text-left text-sm text-slate-700 transition hover:bg-red-50 hover:text-red-600"
                >
                  Logout
                </button>
              </div>
            ) : null}
          </div>
        </div>
      ) : (
        <div className="flex items-center gap-2 justify-between px-1">
          <p className="truncate text-sm font-medium text-slate-700">{displayName}</p>
          <div className="flex shrink-0 items-center gap-0.5">
            <div ref={periodAnchorRef} className="relative">
              <button
                type="button"
                aria-label="Active Period"
                aria-expanded={periodPickerOpen}
                title={periodCaption}
                onClick={() => {
                  setAccountMenuOpen(false);
                  setPeriodPickerOpen((current) => !current);
                }}
                className="flex size-7 items-center justify-center rounded-sm text-slate-400 transition hover:bg-slate-100 hover:text-slate-600"
              >
                <LuCalendarRange className="size-4" strokeWidth={1.5} aria-hidden />
              </button>
              <ActivePeriodPicker
                open={periodPickerOpen}
                onClose={() => setPeriodPickerOpen(false)}
                anchorRef={periodAnchorRef}
                collapsed={collapsed}
              />
            </div>
            <div ref={accountMenuRef} className="relative">
              <button
                type="button"
                aria-label="Account Menu"
                aria-expanded={accountMenuOpen}
                aria-haspopup="menu"
                aria-controls={accountMenuOpen ? accountMenuId : undefined}
                onClick={() => {
                  setPeriodPickerOpen(false);
                  setAccountMenuOpen((current) => !current);
                }}
                className="flex size-7 items-center justify-center rounded-sm text-slate-400 transition hover:bg-slate-100 hover:text-slate-600"
              >
                <LuEllipsisVertical className="size-4" strokeWidth={1.5} aria-hidden />
              </button>
              {accountMenuOpen ? (
                <div
                  id={accountMenuId}
                  role="menu"
                  aria-label="Account Menu"
                  className="absolute bottom-full right-0 z-10 mb-1 min-w-36 rounded-sm border border-slate-200 bg-white py-1 shadow-lg"
                >
                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      setAccountMenuOpen(false);
                      onOpenSettings();
                    }}
                    className="flex w-full px-3 py-2 text-left text-sm text-slate-700 transition hover:bg-blue-50 hover:text-blue-600"
                  >
                    Settings
                  </button>
                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      setAccountMenuOpen(false);
                      void onLogout();
                    }}
                    className="flex w-full px-3 py-2 text-left text-sm text-slate-700 transition hover:bg-red-50 hover:text-red-600"
                  >
                    Logout
                  </button>
                </div>
              ) : null}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
