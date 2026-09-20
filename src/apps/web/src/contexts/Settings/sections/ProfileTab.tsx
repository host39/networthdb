import { useAuth } from "@web/contexts/Auth/Context";
import { useNotifications } from "@web/contexts/Notifications/Context";
import { Details } from "@web/contexts/Settings/sections/profile/Details";
import { Encryption } from "@web/contexts/Settings/sections/profile/Encryption";
import { Security } from "@web/contexts/Settings/sections/profile/Security";
import { Sources } from "@web/contexts/Settings/sections/profile/Sources";
import type { TokenPair } from "@web/utils/api/routes/auth/types";
import { errorMessage } from "@web/utils/errors";
import { useCallback } from "react";

export function ProfileTab() {
  const { logout, completeLogin } = useAuth();
  const { pushNotification } = useNotifications();

  const handleMfaEnrollmentComplete = useCallback(
    async (tokens: TokenPair | null) => {
      if (tokens) {
        try {
          await completeLogin(tokens);
          pushNotification("Multi-factor authentication is enabled.", "success");
        } catch (error) {
          pushNotification(
            errorMessage(
              error,
              "MFA was enabled, but the session could not be refreshed. Sign in again."
            ),
            "error"
          );
          await logout();
        }
        return;
      }
      await logout("mfa_changed");
    },
    [completeLogin, logout, pushNotification]
  );

  const handleMfaRemovalComplete = useCallback(async () => {
    await logout("mfa_changed");
  }, [logout]);

  const handleRecoveryCodesGenerated = useCallback(async () => {
    await logout("recovery_codes");
  }, [logout]);

  return (
    <div className="space-y-6">
      <div className="space-y-1">
        <h3 className="text-lg font-semibold text-slate-900">Profile</h3>
        <p className="text-sm text-slate-500">Update profile and security settings</p>
      </div>

      <Details />

      <Sources />

      <Security
        onMfaEnrollmentComplete={(tokens) => {
          void handleMfaEnrollmentComplete(tokens);
        }}
        onMfaRemovalComplete={() => {
          void handleMfaRemovalComplete();
        }}
        onRecoveryCodesGenerated={() => {
          void handleRecoveryCodesGenerated();
        }}
      />

      <Encryption />
    </div>
  );
}
