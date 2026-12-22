import type { UserResponse } from "@rsauth/contracts";
import { useQuery } from "@tanstack/react-query";
import { signOut } from "@web/api/auth";
import { accountsQuery, encryptionQuery, jobsQuery, meQuery, queryClient } from "@web/api/queries";
import logo from "@web/assets/images/logo.png";
import { SearchDialog } from "@web/components/Search/SearchDialog";
import { HelpDialog } from "@web/components/Shell/HelpDialog";
import { Logo } from "@web/components/Shell/Logo";
import { ShellContext, useSequence, useShell, useShortcut } from "@web/components/Shell/shell";
import { ConfirmDialog } from "@web/components/Ui/ConfirmDialog";
import { Dialog } from "@web/components/Ui/Dialog";
import { Popover } from "@web/components/Ui/Popover";
import { dismiss, useToasts } from "@web/components/Ui/toasts";
import path from "@web/routes/path";
import { useLook } from "@web/settings";
import { accountName } from "@web/utils/accounts";
import { roleName } from "@web/utils/roles";
import { type ReactNode, useCallback, useEffect, useMemo, useState } from "react";
import type { IconType } from "react-icons";
import {
  LuArchive,
  LuChevronLeft,
  LuCircleHelp,
  LuClock3,
  LuCreditCard,
  LuEllipsis,
  LuHouse,
  LuLandmark,
  LuListChecks,
  LuLogOut,
  LuSearch,
  LuSettings,
  LuTags,
  LuX,
} from "react-icons/lu";
import { Link, useLocation, useNavigate } from "react-router-dom";

const NAV: { to: string; label: string; short?: string; icon?: IconType }[] = [
  { to: path.home, label: "Home", icon: LuHouse },
  { to: path.accounts, label: "Accounts", icon: LuLandmark },
  { to: path.cards, label: "Card Benefits", short: "Cards", icon: LuCreditCard },
  { to: path.rules, label: "Rules", icon: LuListChecks },
  { to: path.taxonomy, label: "Categories & Tags" },
];

function isCurrent(to: string, location: string): boolean {
  return to === path.home ? location === to : location.startsWith(to);
}

/** The frame of every signed-in page. */
export function Shell({ children }: { children: ReactNode }) {
  const [opened, setOpened] = useState<"search" | "help" | "leave" | null>(null);
  const navigate = useNavigate();
  const { pathname } = useLocation();
  useLook();

  const shell = useMemo(
    () => ({
      openSearch: () => setOpened("search"),
      openHelp: () => setOpened("help"),
      leave: async () => ((await hasUnsent()) ? setOpened("leave") : endSession()),
    }),
    []
  );
  const places = useMemo(
    () => ({
      h: () => navigate(path.home),
      a: () => navigate(path.accounts),
      r: () => navigate(path.rules),
    }),
    [navigate]
  );
  useSequence("g", places);
  useShortcut("?", shell.openHelp);
  useShortcut(
    "/",
    useCallback(() => document.querySelector<HTMLElement>("[data-filter-search]")?.focus(), [])
  );
  useEffect(() => {
    const press = (event: KeyboardEvent) => {
      if (event.key.toLowerCase() !== "k" || !(event.ctrlKey || event.metaKey)) return;
      event.preventDefault();
      if (!document.querySelector("dialog[open]")) shell.openSearch();
    };
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  }, [shell]);
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new page starts at its top
  useEffect(() => {
    window.scrollTo(0, 0);
  }, [pathname]);

  const close = () => setOpened(null);
  return (
    <ShellContext value={shell}>
      <a
        href="#content"
        className="btn sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-50"
      >
        Skip to Content
      </a>
      <TopBar />
      <main
        id="content"
        className="mx-auto max-w-[1376px] px-3 pb-[calc(84px+env(safe-area-inset-bottom))] md:px-8 md:pb-0"
      >
        {children}
      </main>
      <BottomBar />
      <Toasts />
      {opened === "help" && <HelpDialog onClose={close} />}
      {opened === "leave" && (
        <ConfirmDialog
          title="Sign Out Now?"
          action="Sign Out"
          onConfirm={endSession}
          onClose={close}
        >
          The server does not have your last changes yet. Signing out deletes them with everything
          else on this device.
        </ConfirmDialog>
      )}
      {opened === "search" && <SearchDialog onClose={close} />}
    </ShellContext>
  );
}

/** What the phone's top bar shows: the page's or account's name, and the way back. */
function usePhoneTitle(pathname: string): { title: string; back?: string } {
  const accountId = /^\/accounts\/([^/]+)/.exec(pathname)?.[1];
  const { data: account } = useQuery({
    ...accountsQuery,
    enabled: accountId !== undefined,
    select: (accounts) => accounts.find(({ id }) => id === accountId),
  });
  if (pathname === path.closedAccounts) return { title: "Closed Accounts", back: path.accounts };
  if (accountId) {
    return { title: account ? accountName(account) : "Account", back: path.accounts };
  }
  const entry = NAV.find(({ to }) => isCurrent(to, pathname));
  if (entry) return { title: entry.label };
  const name = pathname.split("/")[1] ?? "";
  return { title: name.charAt(0).toUpperCase() + name.slice(1) };
}

function TopBar() {
  const { pathname } = useLocation();
  const { openSearch } = useShell();
  const { data: user } = useQuery(meQuery);
  const { title, back } = usePhoneTitle(pathname);
  return (
    <header className="sticky top-0 z-30 border-b border-line bg-surface pt-[env(safe-area-inset-top)]">
      <div className="hidden min-h-14 items-center gap-6 px-6 md:flex">
        <Link to={path.home} className="no-underline" aria-label="NetworthDB">
          <Logo />
        </Link>
        <nav aria-label="Main" className="flex min-w-0 gap-3.5 overflow-x-auto lg:gap-[22px]">
          {NAV.map(({ to, label }) => (
            <Link
              key={to}
              to={to}
              className="nav-link"
              aria-current={isCurrent(to, pathname) ? "page" : undefined}
            >
              {label}
            </Link>
          ))}
        </nav>
        <span className="flex-1" />
        <button
          type="button"
          className="btn justify-between bg-surface-2 font-normal text-muted lg:w-[220px]"
          onClick={openSearch}
        >
          <span className="flex items-center gap-2">
            <LuSearch size={15} aria-hidden />
            Search
          </span>
          <kbd className="hidden lg:block">Ctrl K</kbd>
        </button>
        <JobsLink />
        <span className="flex items-center gap-2">
          <Avatar name={user?.displayName} />
          <span className="hidden max-w-40 truncate font-medium xl:block">{user?.displayName}</span>
          <Popover
            name="More"
            button={{ "aria-label": "More" }}
            className="btn btn-icon"
            label={<LuEllipsis size={16} aria-hidden />}
            panelClassName="w-[210px]"
          >
            {(close) => <MenuItems onChosen={close} />}
          </Popover>
        </span>
      </div>
      <div className="flex min-h-14 items-center gap-2 px-3.5 md:hidden">
        {back ? (
          <Link to={back} className="btn btn-bare btn-icon -ml-1" aria-label="Back to Accounts">
            <LuChevronLeft size={20} aria-hidden />
          </Link>
        ) : (
          <img src={logo} alt="" className="logo-mark" width={28} height={28} />
        )}
        <h1 className="min-w-0 flex-1 truncate text-[19px]" id="phone-title">
          {title}
        </h1>
        <button type="button" className="btn btn-icon" aria-label="Search" onClick={openSearch}>
          <LuSearch size={16} aria-hidden />
        </button>
        <PhoneMenu user={user} />
      </div>
    </header>
  );
}

function PhoneMenu({ user }: { user?: UserResponse }) {
  const [open, setOpen] = useState(false);
  const close = () => setOpen(false);
  return (
    <>
      <button
        type="button"
        className="btn btn-icon"
        aria-label="More"
        aria-haspopup="dialog"
        onClick={() => setOpen(true)}
      >
        <LuEllipsis size={16} aria-hidden />
      </button>
      {open && (
        <Dialog
          title={user?.displayName ?? "Menu"}
          subtitle={user && roleName(user.role)}
          onClose={close}
        >
          <div className="-mx-2 flex flex-col text-[15px] [&_.menu-item]:min-h-11 [&_.menu-item]:text-[15px]">
            <MenuItems onChosen={close} phone />
          </div>
        </Dialog>
      )}
    </>
  );
}

/** An encrypted account keeps changes on the device until the server has them. */
async function hasUnsent(): Promise<boolean> {
  return (await queryClient.fetchQuery({ ...encryptionQuery, staleTime: 0 })).unsent > 0;
}

async function endSession(): Promise<void> {
  await signOut();
  queryClient.clear();
}

function MenuItems({ onChosen, phone }: { onChosen: () => void; phone?: boolean }) {
  const { openHelp, leave } = useShell();
  const { pathname } = useLocation();
  const links = [
    { to: path.settings, label: "Settings", icon: LuSettings },
    { to: path.closedAccounts, label: "Closed Accounts", icon: LuArchive },
    ...(phone
      ? [
          { to: path.taxonomy, label: "Categories & Tags", icon: LuTags },
          { to: path.jobs, label: "Jobs", icon: LuClock3 },
        ]
      : []),
  ];
  const role = phone ? undefined : "menuitem";
  return (
    <>
      {links.map(({ to, label, icon: Icon }) => (
        <Link
          key={to}
          to={to}
          role={role}
          className="menu-item"
          aria-current={pathname.startsWith(to) ? "page" : undefined}
          onClick={onChosen}
        >
          <Icon size={16} aria-hidden />
          {label}
        </Link>
      ))}
      <button
        type="button"
        role={role}
        className="menu-item"
        onClick={() => {
          onChosen();
          openHelp();
        }}
      >
        <LuCircleHelp size={16} aria-hidden />
        Help
      </button>
      <hr className="my-1 border-line-soft" />
      <button
        type="button"
        role={role}
        className="menu-item"
        onClick={() => {
          onChosen();
          void leave();
        }}
      >
        <LuLogOut size={16} aria-hidden />
        Sign Out
      </button>
    </>
  );
}

function JobsLink() {
  const { data: jobs = [] } = useQuery(jobsQuery);
  const running = jobs.filter((job) => job.status === "queued" || job.status === "running").length;
  return (
    <Link to={path.jobs} className="btn btn-bare px-0" aria-label={`Jobs, ${running} Running`}>
      <LuClock3 size={15} aria-hidden />
      {running > 0 ? `${running} Running` : "Jobs"}
    </Link>
  );
}

function Avatar({ name = "" }: { name?: string }) {
  const words = name.split(/\s+/).filter(Boolean);
  const initials = [words[0], words.length > 1 ? words.at(-1) : undefined]
    .map((word) => (word ? Array.from(word)[0] : ""))
    .join("");
  return (
    <span
      aria-hidden
      className="flex size-[30px] flex-none items-center justify-center rounded-full bg-ink text-xs font-semibold text-on-ink uppercase"
    >
      {initials}
    </span>
  );
}

function BottomBar() {
  const { pathname } = useLocation();
  return (
    <nav
      aria-label="Main"
      className="fixed inset-x-0 bottom-0 z-30 flex border-t border-line bg-surface pb-[env(safe-area-inset-bottom)] md:hidden"
    >
      {NAV.map(
        ({ to, label, short, icon: Icon }) =>
          Icon && (
            <Link
              key={to}
              to={to}
              aria-current={isCurrent(to, pathname) ? "page" : undefined}
              className="flex h-16 flex-1 flex-col items-center justify-center gap-1 text-[11px] font-semibold text-muted no-underline aria-[current=page]:text-accent"
            >
              <Icon size={20} aria-hidden />
              {short ?? label}
            </Link>
          )
      )}
    </nav>
  );
}

function Toasts() {
  const toasts = useToasts();
  return (
    <div
      role="status"
      aria-live="polite"
      className="pointer-events-none fixed inset-x-3 bottom-20 z-50 flex flex-col items-center gap-2 md:bottom-6"
    >
      {toasts.map((shown) => (
        <div
          key={shown.id}
          className={`pointer-events-auto flex max-w-lg items-center gap-3 rounded-[3px] py-2 pr-2 pl-4 shadow-lg ${
            shown.tone === "bad" ? "bg-alert-soft text-alert" : "bg-ink text-on-ink"
          }`}
        >
          {shown.text}
          <button
            type="button"
            aria-label="Dismiss"
            className="p-1"
            onClick={() => dismiss(shown.id)}
          >
            <LuX size={14} aria-hidden />
          </button>
        </div>
      ))}
    </div>
  );
}
