import genericErrorIllustration from "@web/assets/images/generic-error.svg";
import { CenteredPage } from "@web/components/Layout/CenteredPage";
import path from "@web/routes/path";

export function ErrorView({ onRetry }: { onRetry: () => void }) {
  return (
    <CenteredPage>
      <img
        src={genericErrorIllustration}
        alt="Illustration of an unexpected error"
        className="mx-auto mb-6 h-60 w-auto"
      />
      <h1 className="page-heading">Something Went Wrong</h1>
      <p className="mt-2 text-muted">An unexpected error occurred. Please try again.</p>
      <div className="mt-5 flex justify-center gap-2">
        <button type="button" className="btn btn-primary" onClick={onRetry}>
          Try Again
        </button>
        {/* A full load, in case what broke is still in memory. */}
        <a href={path.home} className="btn">
          Go Home
        </a>
      </div>
    </CenteredPage>
  );
}
