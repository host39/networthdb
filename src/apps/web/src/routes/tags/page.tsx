import { PageTitle } from "@web/components/Layout/PageTitle";
import { Content } from "@web/routes/tags/_parts/Content";

export default function TagsPage() {
  // Set here, outside the suspended content, so the tab is titled while loading or on error.
  return (
    <>
      <PageTitle page="Tags" />
      <Content />
    </>
  );
}
