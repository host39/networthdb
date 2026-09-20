import { useAuth } from "@web/contexts/Auth/Context";
import { useNotifications } from "@web/contexts/Notifications/Context";
import { withVaultDek } from "@web/utils/api/helpers";
import type { E2eeFieldId } from "@web/utils/crypto/client-settings";
import { isE2eeEnabled, parseClientSettings } from "@web/utils/crypto/client-settings";
import { rewriteE2eeFieldStorage } from "@web/utils/crypto/rewrite";
import { errorMessage } from "@web/utils/errors";
import { useCallback, useState } from "react";

type PendingToggle = {
  fieldId: E2eeFieldId;
  fieldLabel: string;
  enable: boolean;
};

export function useE2eeFieldToggle() {
  const { me, applyMe } = useAuth();
  const { pushNotification } = useNotifications();
  const [pending, setPending] = useState<PendingToggle | null>(null);
  const [busy, setBusy] = useState(false);
  const [errors, setErrors] = useState<string[]>([]);

  const settings = parseClientSettings(me?.clientSettings ?? null);

  const requestToggle = useCallback(
    (fieldId: E2eeFieldId, fieldLabel: string) => {
      const currentlyEnabled = isE2eeEnabled(settings, fieldId);
      setErrors([]);
      setPending({
        fieldId,
        fieldLabel,
        enable: !currentlyEnabled,
      });
    },
    [settings]
  );

  const closeModal = useCallback(() => {
    if (!busy) {
      setPending(null);
      setErrors([]);
    }
  }, [busy]);

  const confirmToggle = useCallback(async () => {
    if (!pending || !me) {
      return;
    }

    setBusy(true);
    setErrors([]);
    try {
      const nextMe = await withVaultDek((sessionToken, dek) =>
        rewriteE2eeFieldStorage(sessionToken, me, dek, pending.fieldId, pending.enable)
      );
      await applyMe(nextMe);
      pushNotification(
        pending.enable
          ? `End-to-end encryption is enabled for ${pending.fieldLabel}.`
          : `End-to-end encryption is disabled for ${pending.fieldLabel}.`,
        "success"
      );
      setPending(null);
    } catch (error) {
      setErrors([errorMessage(error, "Could not update field encryption.")]);
    } finally {
      setBusy(false);
    }
  }, [applyMe, me, pending, pushNotification]);

  return { settings, requestToggle, pending, busy, errors, closeModal, confirmToggle };
}
