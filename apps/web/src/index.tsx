import { UpdateNotice } from "@web/components/UpdateNotice/UpdateNotice";
import { startPwa } from "@web/pwa/release";
import "@web/assets/styles/main.css";
import { FetchProvider } from "@web/api/fetch-hooks";
import { DeviceReadProvider } from "@web/api/reads";
import { ErrorBoundary } from "@web/components/Error/ErrorBoundary";
import { AppRouter } from "@web/routes";
import { startEnrollmentLanding } from "@web/routes/enroll/landing";
import { applyLook, storedLook } from "@web/settings";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { BrowserRouter } from "react-router-dom";

startEnrollmentLanding();
applyLook(storedLook());

const container = document.getElementById("root");
if (container) {
  createRoot(container).render(
    <StrictMode>
      <FetchProvider>
        <DeviceReadProvider>
          <BrowserRouter>
            <ErrorBoundary>
              <AppRouter />
            </ErrorBoundary>
            <UpdateNotice />
          </BrowserRouter>
        </DeviceReadProvider>
      </FetchProvider>
    </StrictMode>
  );
}

startPwa();
