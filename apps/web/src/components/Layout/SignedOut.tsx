import { Logo } from "@web/components/Shell/Logo";
import type { FormEvent, ReactNode } from "react";

/** The card on navy that every page before sign-in uses. */
export function SignedOut({
  step,
  title,
  onSubmit,
  children,
}: {
  step?: string;
  title: string;
  onSubmit?: () => void;
  children: ReactNode;
}) {
  const submit = (event: FormEvent) => {
    event.preventDefault();
    onSubmit?.();
  };
  return (
    <div className="flex min-h-dvh items-center justify-center bg-hero p-4">
      <main className="card w-full max-w-[380px] p-6">
        {step ? <p className="section-label">{step}</p> : <Logo />}
        <h1 className="mt-3 mb-4 text-xl">{title}</h1>
        <form className="flex flex-col gap-3.5" onSubmit={submit} noValidate>
          {children}
        </form>
      </main>
    </div>
  );
}
