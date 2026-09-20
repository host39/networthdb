import { PageTitle } from "@web/components/Layout/PageTitle";
import { Content } from "@web/routes/rules/_parts/Content";

export default function RulesPage() {
  // Set here, outside the suspended content, so the tab is titled while loading or on error.
  return (
    <>
      <PageTitle page="Rules" />
      <Content />
    </>
  );
}
