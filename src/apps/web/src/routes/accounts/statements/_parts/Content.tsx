import { PageHeading } from "@web/components/Layout/PageHeading";
import { path } from "@web/router/routes";
import { SyncButton } from "@web/routes/accounts/_parts/SyncButton";
import { Calendar } from "@web/routes/accounts/statements/_parts/Calendar";
import { UploadZipButton } from "@web/routes/accounts/statements/_parts/UploadZipButton";
import { readAccountDetails } from "@web/utils/api/routes/accounts";
import { formatAccountTitle } from "@web/utils/banks";
import { use } from "react";
import { FaArrowLeft } from "react-icons/fa";
import { Link, useParams } from "react-router-dom";

type AccountStatementsContentProps = {
  onUploadSuccess: () => void;
};

export function Content({ onUploadSuccess }: AccountStatementsContentProps) {
  const { accountId } = useParams();

  if (!accountId) {
    throw new Error("Missing account statements route parameters.");
  }

  const details = use(readAccountDetails({ accountId }));

  const accountTitle = formatAccountTitle(details.account.bank, details.account.variant);

  return (
    <div className="mx-auto w-full max-w-4xl">
      <Link
        to={path.accounts.details(accountId)}
        className="mb-6 inline-flex items-center gap-2 text-sm font-medium text-slate-500 transition hover:text-slate-900"
      >
        <FaArrowLeft aria-hidden />
        Back to account
      </Link>

      <PageHeading
        title="Statements"
        description={accountTitle}
        action={
          <div className="flex flex-wrap items-center gap-2">
            <UploadZipButton accountId={details.account.id} onUploadSuccess={onUploadSuccess} />
            <SyncButton
              scope="account"
              accountId={details.account.id}
              onSyncSettled={onUploadSuccess}
            />
            <SyncButton
              scope="account"
              accountId={details.account.id}
              variant="forced"
              onSyncSettled={onUploadSuccess}
            />
          </div>
        }
      />

      <Calendar details={details} onUploadSuccess={onUploadSuccess} />
    </div>
  );
}
