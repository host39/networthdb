import { PageTitle } from "@web/components/Layout/PageTitle";
import { Content } from "@web/routes/credit-cards/_parts/Content";

export default function CreditCardsPage() {
  // Set here, outside the suspended content, so the tab is titled while loading or on error.
  return (
    <>
      <PageTitle page="Credit Card Benefits" />
      <Content />
    </>
  );
}
