import { Logo } from "@web/components/Brand/Logo";
import { SidebarUserMenu } from "@web/components/Layout/SidebarUserMenu";
import { useAuth } from "@web/contexts/Auth/Context";
import { useSettings } from "@web/contexts/Settings/Context";
import { routes } from "@web/router/routes";
import { buildSidebarNavEntries, sidebarGroupMatchesPath } from "@web/router/sidebar-nav";
import type { RouteConfig } from "@web/router/types";
import { type ReactNode, useEffect, useState } from "react";
import { LuChevronDown, LuChevronRight, LuChevronsLeft, LuChevronsRight } from "react-icons/lu";
import { NavLink, useLocation, useNavigate } from "react-router-dom";

const SIDEBAR_COLLAPSED_KEY = "networth.sidebar.collapsed";

const navRoutes = routes.filter((route) => route.sidebar?.show === true);
const sidebarNavEntries = buildSidebarNavEntries(navRoutes);

function readSidebarCollapsed(): boolean {
  try {
    return localStorage.getItem(SIDEBAR_COLLAPSED_KEY) === "true";
  } catch {
    return false;
  }
}

function writeSidebarCollapsed(collapsed: boolean) {
  try {
    localStorage.setItem(SIDEBAR_COLLAPSED_KEY, String(collapsed));
  } catch {
    // Ignore storage failures (private browsing, quota, etc.)
  }
}

function topLevelNavClass(isActive: boolean, collapsed: boolean) {
  const base = collapsed
    ? "flex items-center justify-center rounded-sm p-2 text-sm font-medium transition"
    : "flex items-center gap-3 rounded-sm px-3 py-2 text-sm font-medium transition";

  return isActive
    ? `${base} bg-blue-50 text-blue-700`
    : `${base} text-slate-500 hover:bg-slate-100 hover:text-slate-900`;
}

function nestedNavClass(isActive: boolean) {
  const base = "flex items-center gap-3 rounded-sm py-2 pl-9 pr-3 text-sm font-medium transition";
  return isActive
    ? `${base} bg-blue-50 text-blue-700`
    : `${base} text-slate-500 hover:bg-slate-100 hover:text-slate-900`;
}

function groupHeaderClass(isChildActive: boolean) {
  const base = "flex w-full items-center gap-3 rounded-sm px-3 py-2 text-sm font-medium transition";
  return isChildActive
    ? `${base} text-blue-700`
    : `${base} text-slate-500 hover:bg-slate-100 hover:text-slate-900`;
}

function SidebarNavRoute({
  route,
  collapsed,
  className,
}: {
  route: RouteConfig;
  collapsed: boolean;
  className: (isActive: boolean) => string;
}) {
  return (
    <NavLink
      to={route.path}
      end={route.path === "/"}
      title={collapsed ? route.label : undefined}
      aria-label={collapsed ? route.label : undefined}
      className={({ isActive }) => className(isActive)}
    >
      <span className="text-lg" aria-hidden>
        {route.sidebar?.icon}
      </span>
      {collapsed ? null : route.label}
    </NavLink>
  );
}

function SidebarNavGroup({
  label,
  icon,
  routes: groupRoutes,
  collapsed,
}: {
  label: string;
  icon: ReactNode;
  routes: RouteConfig[];
  collapsed: boolean;
}) {
  const { pathname } = useLocation();
  const childActive = sidebarGroupMatchesPath(groupRoutes, pathname);
  const [expanded, setExpanded] = useState(() => childActive);

  useEffect(() => {
    if (childActive) {
      setExpanded(true);
    }
  }, [childActive]);

  if (collapsed) {
    return (
      <>
        {groupRoutes.map((route) => (
          <SidebarNavRoute
            key={route.path}
            route={route}
            collapsed={collapsed}
            className={(isActive) => topLevelNavClass(isActive, collapsed)}
          />
        ))}
      </>
    );
  }

  return (
    <div className="flex flex-col gap-1">
      <button
        type="button"
        aria-expanded={expanded}
        onClick={() => setExpanded((current) => !current)}
        className={groupHeaderClass(childActive)}
      >
        <span className="text-lg" aria-hidden>
          {icon}
        </span>
        <span className="min-w-0 flex-1 truncate text-left">{label}</span>
        {expanded ? (
          <LuChevronDown className="size-4 shrink-0 text-slate-400" strokeWidth={1.5} aria-hidden />
        ) : (
          <LuChevronRight
            className="size-4 shrink-0 text-slate-400"
            strokeWidth={1.5}
            aria-hidden
          />
        )}
      </button>
      {expanded ? (
        <div className="flex flex-col gap-1">
          {groupRoutes.map((route) => (
            <SidebarNavRoute
              key={route.path}
              route={route}
              collapsed={collapsed}
              className={(isActive) => nestedNavClass(isActive)}
            />
          ))}
        </div>
      ) : null}
    </div>
  );
}

function SidebarToggleButton({
  collapsed,
  onToggle,
  className,
}: {
  collapsed: boolean;
  onToggle: () => void;
  className?: string;
}) {
  return (
    <button
      type="button"
      onClick={onToggle}
      aria-label={collapsed ? "Expand Sidebar" : "Collapse Sidebar"}
      className={[
        "flex size-8 shrink-0 items-center justify-center rounded-sm text-slate-400 transition hover:bg-slate-100 hover:text-slate-600 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-blue-600",
        className ?? "",
      ].join(" ")}
    >
      {collapsed ? (
        <LuChevronsRight className="size-4" strokeWidth={1.5} aria-hidden />
      ) : (
        <LuChevronsLeft className="size-4" strokeWidth={1.5} aria-hidden />
      )}
    </button>
  );
}

export function Sidebar() {
  const { user, logout } = useAuth();
  const { openSettings } = useSettings();
  const _navigate = useNavigate();
  const [collapsed, setCollapsed] = useState(readSidebarCollapsed);

  function toggleCollapsed() {
    setCollapsed((current) => {
      const next = !current;
      writeSidebarCollapsed(next);
      return next;
    });
  }

  async function handleLogout() {
    await logout();
  }

  return (
    <aside
      className={[
        "relative flex h-screen shrink-0 flex-col border-r border-slate-200 bg-white transition-[width] duration-200",
        collapsed ? "w-16" : "w-56",
      ].join(" ")}
    >
      <div
        className={[
          "shrink-0 border-b border-slate-200",
          collapsed ? "flex flex-col items-center gap-2 p-2" : "flex items-center gap-3 px-4 py-3",
        ].join(" ")}
      >
        <Logo
          variant={collapsed ? "mark" : "icon"}
          className={collapsed ? "h-11 w-11 shrink-0 object-contain" : undefined}
        />
        {collapsed ? null : (
          <div className="min-w-0 flex-1 leading-none">
            <p className="text-base font-semibold text-slate-900">NetworthDB</p>
            <p className="mt-1 text-[11px] text-slate-500">Networth Insights</p>
          </div>
        )}
        <SidebarToggleButton
          collapsed={collapsed}
          onToggle={toggleCollapsed}
          className={collapsed ? undefined : "shrink-0"}
        />
      </div>
      <nav
        className={[
          "flex min-h-0 flex-1 flex-col gap-1",
          collapsed ? "overflow-visible p-2" : "overflow-y-auto p-4",
        ].join(" ")}
      >
        {sidebarNavEntries.map((entry) =>
          entry.kind === "route" ? (
            <SidebarNavRoute
              key={entry.route.path}
              route={entry.route}
              collapsed={collapsed}
              className={(isActive) => topLevelNavClass(isActive, collapsed)}
            />
          ) : (
            <SidebarNavGroup
              key={entry.id}
              label={entry.label}
              icon={entry.icon}
              routes={entry.routes}
              collapsed={collapsed}
            />
          )
        )}
      </nav>
      {user ? (
        <div
          className={["shrink-0 border-t border-slate-200", collapsed ? "p-2" : "p-4"].join(" ")}
        >
          <SidebarUserMenu
            displayName={user.displayName ?? user.username}
            collapsed={collapsed}
            onLogout={handleLogout}
            onOpenSettings={openSettings}
          />
        </div>
      ) : null}
    </aside>
  );
}
