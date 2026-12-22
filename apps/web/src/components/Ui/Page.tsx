import { describe } from "@web/api/client";
import { PageTitle } from "@web/components/Layout/PageTitle";
import type { ReactNode } from "react";
import { LuChevronLeft, LuLoaderCircle } from "react-icons/lu";
import { Link } from "react-router-dom";

type PageProps = {
  title: string;
  /** For the browser tab when the heading is not enough. Home has none. */
  tab?: string | null;
  subtitle?: ReactNode;
  back?: { to: string; label: string };
  actions?: ReactNode;
  children: ReactNode;
};

/** The heading, its buttons and the content. On a phone the top bar shows the heading. */
export function Page({ title, tab = title, subtitle, back, actions, children }: PageProps) {
  return (
    <>
      <PageTitle page={tab ?? undefined} />
      <header
        className={`${actions ? "flex" : "hidden md:flex"} flex-wrap items-end justify-between gap-3 py-3 md:pt-[22px] md:pb-4`}
      >
        <div className="hidden min-w-0 md:block">
          {back && (
            <Link
              to={back.to}
              className="mb-1 inline-flex items-center gap-1 text-[13px] font-medium no-underline"
            >
              <LuChevronLeft size={15} aria-hidden />
              {back.label}
            </Link>
          )}
          <h1 className="page-heading">{title}</h1>
          {subtitle && <p className="mt-1 text-muted">{subtitle}</p>}
        </div>
        {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
      </header>
      <div className={`flex flex-col gap-3 pb-9 md:gap-5 ${actions ? "" : "pt-3 md:pt-0"}`}>
        {children}
      </div>
    </>
  );
}

export function Loading({ label = "Loading" }: { label?: string }) {
  return (
    <p role="status" className="flex items-center gap-2 py-6 text-muted">
      <LuLoaderCircle size={16} aria-hidden className="spin" />
      {label}
    </p>
  );
}

type Loadable = {
  data?: unknown;
  error: Error | null;
  isPending: boolean;
  refetch: () => unknown;
};

/** The content once every query answered; until then, or after a failure, what happened. */
export function Loaded({ queries, children }: { queries: Loadable[]; children: () => ReactNode }) {
  // Data that is already shown stays when reading it again fails.
  const broken = queries.filter((query) => query.error && query.data === undefined);
  if (broken[0]?.error) {
    return (
      <div role="alert" className="card card-body flex flex-wrap items-center gap-3">
        <span className="flex-1">{describe(broken[0].error)}</span>
        <button
          type="button"
          className="btn"
          onClick={() => {
            for (const query of broken) query.refetch();
          }}
        >
          Try Again
        </button>
      </div>
    );
  }
  if (queries.some((query) => query.isPending)) return <Loading />;
  return children();
}

export function Empty({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="card flex flex-col items-center gap-2 px-6 py-12 text-center">
      <h2 className="text-lg">{title}</h2>
      {children && <div className="max-w-md text-muted">{children}</div>}
    </div>
  );
}
