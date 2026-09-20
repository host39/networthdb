import { PageTitle } from "@web/components/Layout/PageTitle";
import { Content } from "@web/routes/categories/_parts/Content";

export default function CategoriesPage() {
  // Set here, outside the suspended content, so the tab is titled while loading or on error.
  return (
    <>
      <PageTitle page="Categories" />
      <Content />
    </>
  );
}
