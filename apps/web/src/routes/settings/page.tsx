import { useQuery } from "@tanstack/react-query";
import { meQuery } from "@web/api/queries";
import { Page } from "@web/components/Ui/Page";
import { settingsPath } from "@web/routes/path";
import { Appearance } from "@web/routes/settings/Appearance";
import { Backup } from "@web/routes/settings/Backup";
import { Encryption } from "@web/routes/settings/Encryption";
import { Profile } from "@web/routes/settings/Profile";
import { Security } from "@web/routes/settings/Security";
import { Sources } from "@web/routes/settings/Sources";
import { Tokens } from "@web/routes/settings/Tokens";
import { Users } from "@web/routes/settings/Users";
import { type ComponentType, useEffect, useRef } from "react";
import type { IconType } from "react-icons";
import {
  LuEye,
  LuKeyRound,
  LuLock,
  LuMail,
  LuPackage,
  LuShield,
  LuUser,
  LuUsers,
} from "react-icons/lu";
import { Link, Navigate, useParams } from "react-router-dom";

type Section = {
  id: string;
  label: string;
  icon: IconType;
  content: ComponentType;
  administrators?: boolean;
};

const SECTIONS: Section[] = [
  { id: "profile", label: "Profile", icon: LuUser, content: Profile },
  { id: "appearance", label: "Appearance", icon: LuEye, content: Appearance },
  { id: "security", label: "Security", icon: LuShield, content: Security },
  { id: "encryption", label: "Encryption", icon: LuLock, content: Encryption },
  { id: "tokens", label: "Access Tokens", icon: LuKeyRound, content: Tokens },
  { id: "sources", label: "Statement Sources", icon: LuMail, content: Sources },
  { id: "backup", label: "Backup & Restore", icon: LuPackage, content: Backup },
  { id: "users", label: "Users", icon: LuUsers, content: Users, administrators: true },
];

export default function SettingsPage() {
  const { section = "profile" } = useParams();
  const { data: user } = useQuery(meQuery);
  const nav = useRef<HTMLElement>(null);
  // On a phone the sections are one row that scrolls sideways.
  // biome-ignore lint/correctness/useExhaustiveDependencies: runs when another section opens
  useEffect(() => {
    const row = nav.current;
    const link = row?.querySelector<HTMLElement>("[aria-current]");
    if (row && link) row.scrollLeft = link.offsetLeft - (row.clientWidth - link.offsetWidth) / 2;
  }, [section, user]);
  const shown = SECTIONS.filter(
    ({ administrators }) => !administrators || user?.role === "administrator"
  );
  const current = SECTIONS.find(({ id }) => id === section);
  if (!current) return <Navigate to={settingsPath("profile")} replace />;
  const Content = current.content;
  return (
    <Page title="Settings" tab={`${current.label} Settings`}>
      <div className="grid items-start gap-3 md:grid-cols-[220px_minmax(0,760px)] md:gap-[22px]">
        <nav
          ref={nav}
          aria-label="Settings"
          className="relative flex gap-1 overflow-x-auto md:flex-col md:overflow-visible md:rounded-[2px] md:border md:border-line md:bg-surface md:p-2"
        >
          {shown.map(({ id, label, icon: Icon }) => (
            <Link
              key={id}
              to={settingsPath(id)}
              className="menu-item w-auto flex-none whitespace-nowrap md:w-full"
              aria-current={id === current.id ? "page" : undefined}
            >
              <Icon size={15} aria-hidden />
              {label}
            </Link>
          ))}
        </nav>
        <div className="flex min-w-0 flex-col gap-3 md:gap-3.5">
          <Content />
        </div>
      </div>
    </Page>
  );
}
