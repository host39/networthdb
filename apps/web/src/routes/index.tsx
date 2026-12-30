import { describe } from "@web/api/client";
import { AccountReadProvider, BookReadProvider, useDevice } from "@web/api/reads";
import { Shell } from "@web/components/Shell/Shell";
import { AppLoading } from "@web/components/Suspense/AppLoading";
import { Failure } from "@web/components/Ui/Failure";
import { Loading } from "@web/components/Ui/Page";
import { isNative } from "@web/native";
import ConnectPage from "@web/routes/connect/page";
import { EncryptionGate } from "@web/routes/encryption/Gate";
import HomePage from "@web/routes/home/page";
import NotFoundPage from "@web/routes/not-found/page";
import path from "@web/routes/path";
import SignInPage from "@web/routes/sign-in/page";
import { useSession } from "@web/session";
import { lazy, Suspense } from "react";
import { Route, Routes } from "react-router-dom";

const AccountsPage = lazy(() => import("@web/routes/accounts/page"));
const ClosedAccountsPage = lazy(() => import("@web/routes/accounts/closed"));
const LedgerPage = lazy(() => import("@web/routes/account/page"));
const StatementsPage = lazy(() => import("@web/routes/account/statements"));
const AccountDetailsPage = lazy(() => import("@web/routes/account/details"));
const TransactionsPage = lazy(() => import("@web/routes/transactions/page"));
const CardsPage = lazy(() => import("@web/routes/cards/page"));
const RulesPage = lazy(() => import("@web/routes/rules/page"));
const TaxonomyPage = lazy(() => import("@web/routes/taxonomy/page"));
const JobsPage = lazy(() => import("@web/routes/jobs/page"));
const SettingsPage = lazy(() => import("@web/routes/settings/page"));
const RecoveryPage = lazy(() => import("@web/routes/recovery/page"));
const EnrollPage = lazy(() => import("@web/routes/enroll/page"));

export function AppRouter() {
  const session = useSession();
  const device = useDevice();
  if (isNative()) {
    if (device.error) return <Failure text={describe(device.error)} />;
    if (!device.data) return <AppLoading />;
    if (!device.data.server) return <ConnectPage />;
  }
  return (
    <Suspense fallback={<AppLoading />}>
      <Routes>
        <Route path={path.recovery} element={<RecoveryPage />} />
        <Route path={path.enroll} element={<EnrollPage />} />
        <Route path="*" element={session ? <SignedIn key={session.user.id} /> : <SignInPage />} />
      </Routes>
    </Suspense>
  );
}

function SignedIn() {
  return (
    <AccountReadProvider>
      <EncryptionGate>
        <BookReadProvider>
          <Shell>
            <Suspense fallback={<Loading />}>
              <Routes>
                <Route path={path.home} element={<HomePage />} />
                <Route path={path.accounts} element={<AccountsPage />} />
                <Route path={path.closedAccounts} element={<ClosedAccountsPage />} />
                <Route path={path.account} element={<LedgerPage />} />
                <Route path={path.statements} element={<StatementsPage />} />
                <Route path={path.accountDetails} element={<AccountDetailsPage />} />
                <Route path={path.transactions} element={<TransactionsPage />} />
                <Route path={path.cards} element={<CardsPage />} />
                <Route path={path.rules} element={<RulesPage />} />
                <Route path={path.taxonomy} element={<TaxonomyPage />} />
                <Route path={path.jobs} element={<JobsPage />} />
                <Route path={path.settings} element={<SettingsPage />} />
                <Route path={path.settingsSection} element={<SettingsPage />} />
                <Route path={path.notFound} element={<NotFoundPage />} />
              </Routes>
            </Suspense>
          </Shell>
        </BookReadProvider>
      </EncryptionGate>
    </AccountReadProvider>
  );
}
