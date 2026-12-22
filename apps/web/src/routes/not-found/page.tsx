import notFoundIllustration from "@web/assets/images/page-not-found.svg";
import { CenteredPage } from "@web/components/Layout/CenteredPage";
import { PageTitle } from "@web/components/Layout/PageTitle";
import path from "@web/routes/path";
import { Link } from "react-router-dom";

export default function NotFoundPage() {
  return (
    <CenteredPage>
      <PageTitle page="Page Not Found" />
      <img
        src={notFoundIllustration}
        alt="Illustration of a page not found error"
        className="mx-auto mb-6 h-60 w-auto"
      />
      <h1 className="page-heading">Page Not Found</h1>
      <p className="mt-2 text-muted">
        The page you are looking for does not exist or may have been moved.
      </p>
      <Link to={path.home} className="btn btn-primary mt-5">
        Back to Home
      </Link>
    </CenteredPage>
  );
}
