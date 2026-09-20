import { PrimaryButton, SecondaryButton } from "@web/components/Button";
import { FormErrorSummary } from "@web/components/Fields/FormErrorSummary";
import { FormRow } from "@web/components/Fields/FormRow";
import { useAuth } from "@web/contexts/Auth/Context";
import { Card } from "@web/contexts/Settings/components/Card";
import { Shell } from "@web/contexts/Settings/components/encryption/Shell";
import { Confirm } from "@web/contexts/Settings/modals/security/Confirm";
import { profileChanges, saveProfile } from "@web/contexts/Settings/sections/profile/save";
import { clearRecoveryEmail } from "@web/utils/api/routes/auth";
import { ApiError } from "@web/utils/api/types";
import { useE2eeFieldEnabled } from "@web/utils/crypto/field";
import { errorMessage } from "@web/utils/errors";
import { type SubmitEvent, useEffect, useRef, useState } from "react";
import { FaCheckCircle } from "react-icons/fa";

/** What the password prompt is confirming; null while it is closed. */
type Confirming = "save" | "clear-recovery" | null;

const CONFIRM_COPY = {
  save: {
    title: "Confirm changes",
    description: "Enter your current password to save username or recovery email changes.",
    confirmLabel: undefined,
  },
  "clear-recovery": {
    title: "Clear recovery email",
    description: "Confirm your password to remove the enrolled recovery email.",
    confirmLabel: "Clear",
  },
};

export function Details() {
  const { user, updateDisplayName, applyMe, completeLogin } = useAuth();
  const encryptName = useE2eeFieldEnabled("display_name");

  const [name, setName] = useState(user?.displayName ?? "");
  const [username, setUsername] = useState(user?.username ?? "");
  const [recoveryEmail, setRecoveryEmail] = useState("");
  const [saving, setSaving] = useState(false);
  const [errorMessages, setErrorMessages] = useState<string[]>([]);
  const [saved, setSaved] = useState(false);
  const [confirming, setConfirming] = useState<Confirming>(null);
  const [confirmErrors, setConfirmErrors] = useState<string[]>([]);
  // State updates land a render late, so a ref guards against a double submit.
  const inFlight = useRef(false);

  useEffect(() => {
    setUsername(user?.username ?? "");
    setName(user?.displayName ?? "");
  }, [user?.username, user?.displayName]);

  useEffect(() => {
    if (!saved) {
      return;
    }
    const timer = setTimeout(() => {
      setSaved(false);
    }, 3000);
    return () => clearTimeout(timer);
  }, [saved]);

  if (!user) {
    return null;
  }
  const account = user;

  function openConfirm(purpose: Confirming) {
    setConfirmErrors([]);
    setConfirming(purpose);
  }

  // A wrong password keeps the prompt open; anything else is reported on the form.
  function reportFailure(error: unknown, fallback: string) {
    const status = error instanceof ApiError ? error.status : null;
    if (status === 401 && confirming) {
      setConfirmErrors(["Password is incorrect."]);
      return;
    }
    setConfirming(null);
    setErrorMessages([
      status === 409 ? "Username is already taken." : errorMessage(error, fallback),
    ]);
  }

  async function run(action: () => Promise<boolean>, fallback: string) {
    if (inFlight.current) {
      return;
    }
    inFlight.current = true;
    setSaving(true);
    setErrorMessages([]);
    setConfirmErrors([]);
    setSaved(false);
    try {
      if (await action()) {
        setConfirming(null);
        setSaved(true);
      }
    } catch (error) {
      reportFailure(error, fallback);
    } finally {
      inFlight.current = false;
      setSaving(false);
    }
  }

  function save(password?: string) {
    return run(async () => {
      const outcome = await saveProfile(profileChanges(account, name, username, recoveryEmail), {
        encryptName,
        password,
        completeLogin,
        updateDisplayName,
        applyMe,
      });
      if (outcome === "password_required") {
        openConfirm("save");
        return false;
      }
      setRecoveryEmail("");
      return true;
    }, "Could not save profile changes.");
  }

  function clearRecovery(password: string) {
    return run(async () => {
      await applyMe(await clearRecoveryEmail({ currentPassword: password }));
      return true;
    }, "Could not clear recovery email.");
  }

  function handleSubmit(event: SubmitEvent<HTMLFormElement>) {
    event.preventDefault();
    const changes = profileChanges(account, name, username, recoveryEmail);
    if (!changes.usernameChanged && !changes.nameChanged && !changes.wantsRecovery) {
      setSaved(false);
      setErrorMessages(["No changes to save."]);
      return;
    }
    void save();
  }

  return (
    <>
      <Card
        title="Details"
        description="You may need to re-enter your password to save some changes."
      >
        <form id="profile-details-form" className="space-y-4" onSubmit={handleSubmit} noValidate>
          <FormErrorSummary messages={errorMessages} />

          <FormRow
            label="Name"
            htmlFor="profile-name"
            infoAriaLabel="About name"
            info={<p className="font-medium text-slate-800">This field is optional.</p>}
          >
            <Shell kind={encryptName ? "e2ee" : "server_plain"}>
              <input
                id="profile-name"
                type="text"
                value={name}
                onChange={(event) => {
                  setName(event.target.value);
                  setSaved(false);
                }}
                disabled={saving}
                className="form-input-inner"
                autoComplete="name"
              />
            </Shell>
          </FormRow>

          <FormRow
            label="Username"
            htmlFor="profile-username"
            infoAriaLabel="About username"
            info={
              <>
                <p className="font-medium text-slate-800">This field is required.</p>
                <p>Your sign-in username.</p>
              </>
            }
          >
            <Shell kind="server_plain">
              <input
                id="profile-username"
                type="text"
                value={username}
                onChange={(event) => {
                  setUsername(event.target.value);
                  setSaved(false);
                }}
                disabled={saving}
                className="form-input-inner"
                autoComplete="username"
              />
            </Shell>
          </FormRow>

          <FormRow
            label="Recovery Email"
            htmlFor="profile-recovery-email"
            infoAriaLabel="About recovery email"
            info={<p className="font-medium text-slate-800">This field is optional.</p>}
          >
            <div className="flex flex-col gap-2 sm:flex-row sm:items-center">
              <Shell
                kind="server_hashed"
                leading={
                  <span
                    className={`shrink-0 border-r border-slate-200 px-3 py-2 text-xs font-medium ${
                      account.recoveryEmailEnabled ? "text-green-700" : "text-red-600"
                    }`}
                  >
                    {account.recoveryEmailEnabled ? "Enrolled" : "Unenrolled"}
                  </span>
                }
              >
                <input
                  id="profile-recovery-email"
                  type="email"
                  value={recoveryEmail}
                  onChange={(event) => {
                    setRecoveryEmail(event.target.value);
                    setSaved(false);
                  }}
                  disabled={saving}
                  placeholder={
                    account.recoveryEmailEnabled
                      ? "New address to replace enrolled email"
                      : "you@example.com"
                  }
                  className="form-input-inner"
                  autoComplete="email"
                />
              </Shell>
              {account.recoveryEmailEnabled ? (
                <SecondaryButton
                  type="button"
                  disabled={saving}
                  onClick={() => openConfirm("clear-recovery")}
                >
                  Clear
                </SecondaryButton>
              ) : null}
            </div>
          </FormRow>

          <div className="flex items-center justify-end gap-3 sm:pl-[156px]">
            {saved ? (
              <p className="inline-flex items-center gap-1.5 text-sm text-green-700">
                <FaCheckCircle aria-hidden className="h-4 w-4" />
                Saved
              </p>
            ) : null}
            <PrimaryButton type="submit" disabled={saving} aria-busy={saving}>
              {saving ? "Saving…" : "Save"}
            </PrimaryButton>
          </div>
        </form>
      </Card>

      <Confirm
        isOpen={confirming !== null}
        {...CONFIRM_COPY[confirming ?? "save"]}
        submitting={saving}
        errorMessages={confirmErrors}
        onClose={() => {
          if (!saving) {
            setConfirming(null);
          }
        }}
        onConfirm={(password) => {
          void (confirming === "clear-recovery" ? clearRecovery(password) : save(password));
        }}
      />
    </>
  );
}
