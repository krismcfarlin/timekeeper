import { useEffect, useState } from "react";
import { useCloudSync } from "../lib/cloud-context";
import { useActiveTimer } from "../lib/timer-context";
import { Button, ErrorMessage, Field, PageHeader } from "../components/ui";

const labels = {
  sign_in: "Connect account",
  sign_up: "Create cloud account",
  confirm: "Confirm email",
  forgot_password: "Send reset code",
  reset_password: "Reset cloud password",
};
const titles = {
  sign_in: "Connect your cloud account",
  sign_up: "Create a cloud account",
  confirm: "Confirm your email",
  forgot_password: "Reset your cloud password",
  reset_password: "Choose a new password",
};
const resultLabels = {
  uploaded: "Device changes saved to the cloud.",
  downloaded: "Cloud copy saved to this device.",
  current: "Your workspace is up to date.",
  conflict: "Both workspaces have changes. Choose a copy below.",
};

export default function SyncSettings() {
  const cloud = useCloudSync(),
    active = useActiveTimer();
  const [mode, setMode] = useState("sign_in"),
    [email, setEmail] = useState(""),
    [password, setPassword] = useState(""),
    [code, setCode] = useState(""),
    [reconnect, setReconnect] = useState(false);
  const { status, busy, outcome } = cloud;
  const { refresh } = cloud;
  useEffect(() => {
    refresh();
  }, [refresh]);
  const disabled = busy || Boolean(active.timer) || Boolean(active.busy);

  async function submit(event) {
    event.preventDefault();
    const reply = await cloud.command({
      action: mode,
      email,
      ...(["sign_in", "sign_up", "reset_password"].includes(mode)
        ? { password }
        : {}),
      ...(["confirm", "reset_password"].includes(mode) ? { code } : {}),
    });
    setPassword("");
    if (!reply) return;
    if (mode === "sign_up") setMode("confirm");
    if (mode === "forgot_password") setMode("reset_password");
    if (mode === "confirm" || mode === "reset_password") {
      setMode("sign_in");
      setCode("");
    }
    if (mode === "sign_in") setReconnect(false);
  }

  async function choose(action) {
    const prompt =
      action === "use_cloud"
        ? "Replace this device's entire workspace with the cloud copy? A local recovery backup will be kept first."
        : "Replace the cloud workspace with this device's entire copy? Other devices will receive this copy on their next sync.";
    if (!window.confirm(prompt)) return;
    await cloud.command({
      action: "sync",
      choice: {
        action,
        local_revision: outcome.local_revision,
        cloud_version: outcome.cloud_version,
      },
    });
  }

  return (
    <div className="sync-settings">
      <PageHeader
        title="Account & sync"
        subtitle="Your work stays on this device. Cloud sync is optional."
      />
      <ErrorMessage error={cloud.error} retry={cloud.refresh} />
      <ErrorMessage error={status?.credential_error} retry={cloud.refresh} />
      {cloud.message && (
        <p className="success-message" role="status">
          {cloud.message}
        </p>
      )}
      {cloud.loading && <p role="status">Checking cloud settings...</p>}
      {status && (
        <>
          {outcome?.kind === "conflict" && (
            <section
              className="sync-conflict"
              aria-labelledby="conflict-heading"
            >
              <h2 id="conflict-heading">Choose the workspace to keep</h2>
              <p>
                This device and the cloud have changes that cannot be combined
                automatically. The choice applies to the whole workspace,
                including invoices.
              </p>
              <dl className="sync-counts">
                <div>
                  <dt>This device</dt>
                  <dd>{outcome.local_records} records</dd>
                </div>
                <div>
                  <dt>Cloud copy</dt>
                  <dd>{outcome.cloud_records} records</dd>
                </div>
              </dl>
              <p>
                Choosing the cloud copy creates a local recovery backup first.
                Keeping this device replaces the cloud copy, not individual
                records.
              </p>
              <div className="actions">
                <Button
                  disabled={disabled}
                  onClick={() => choose("keep_device")}
                >
                  Keep this device
                </Button>
                <Button disabled={disabled} onClick={() => choose("use_cloud")}>
                  Use cloud copy
                </Button>
              </div>
            </section>
          )}
          <section
            className="sync-section"
            aria-labelledby="workspace-sync-heading"
          >
            <div>
              <h2 id="workspace-sync-heading">
                One workspace, across your devices
              </h2>
              <p>
                Clients, projects, tasks, time entries and invoices travel
                together. Your local password does not.
              </p>
            </div>
            <div className="sync-detail">
              {!status.configured ? (
                <>
                  <strong>Cloud sync is not configured in this build.</strong>
                  <p>
                    The AWS service has not been connected. You can keep
                    tracking time and making invoices locally.
                  </p>
                </>
              ) : !status.supported ? (
                <>
                  <strong>
                    Secure cloud sign-in is not available on this platform yet.
                  </strong>
                  <p>
                    This build supports macOS Keychain. iPhone, iPad and Android
                    need their native credential-vault integration before cloud
                    sign-in is enabled.
                  </p>
                </>
              ) : status.connected ? (
                <>
                  <strong>{status.email || "Cloud account connected"}</strong>
                  <p>
                    {status.dirty
                      ? "This device has changes to sync."
                      : "No new device changes."}
                    {status.pending
                      ? " An interrupted upload will be retried first."
                      : ""}
                  </p>
                  <div className="actions">
                    <Button
                      variant="primary"
                      disabled={disabled}
                      onClick={() =>
                        cloud.command({ action: "sync", choice: null })
                      }
                    >
                      {busy ? "Working..." : "Check for updates"}
                    </Button>
                    <Button
                      disabled={busy}
                      onClick={() => setReconnect(!reconnect)}
                    >
                      Sign in again
                    </Button>
                    <Button
                      disabled={busy}
                      onClick={() => {
                        if (
                          window.confirm(
                            "Disconnect cloud sync on this device? Local records stay here and remain linked to this account.",
                          )
                        )
                          cloud.command({ action: "disconnect" });
                      }}
                    >
                      Disconnect
                    </Button>
                  </div>
                </>
              ) : (
                <>
                  <strong>Not connected to a cloud account</strong>
                  <p>
                    Sign in below to connect this device. Local records are
                    never silently replaced during first-time pairing.
                  </p>
                </>
              )}
              {status.linked && (
                <p className="hint">
                  This workspace stays linked to its original cloud account,
                  even after disconnecting.
                </p>
              )}
              {active.timer && (
                <p className="sync-notice">
                  Stop and save your timer before syncing or restoring a backup.
                </p>
              )}
              {outcome && outcome.kind !== "conflict" && (
                <p role="status">{resultLabels[outcome.kind]}</p>
              )}
              {cloud.checkedAt && (
                <p className="hint">
                  Last checked this session at{" "}
                  {cloud.checkedAt.toLocaleTimeString([], {
                    hour: "numeric",
                    minute: "2-digit",
                  })}
                  .
                </p>
              )}
            </div>
          </section>

          {status.configured &&
            status.supported &&
            (!status.connected || reconnect) && (
              <section
                className="sync-section"
                aria-labelledby="cloud-account-heading"
              >
                <div>
                  <h2 id="cloud-account-heading">{titles[mode]}</h2>
                  <p>
                    Separate from the password you use to unlock Timekeeper. The
                    refresh credential stays in macOS Keychain.
                  </p>
                </div>
                <form onSubmit={submit} className="sync-account-form">
                  <fieldset className="form-fields" disabled={busy}>
                    <Field label="Cloud email">
                      <input
                        type="email"
                        autoComplete="username"
                        required
                        maxLength={254}
                        value={email}
                        onChange={(e) => setEmail(e.target.value)}
                      />
                    </Field>
                    {["sign_in", "sign_up", "reset_password"].includes(
                      mode,
                    ) && (
                      <Field
                        label={
                          mode === "reset_password"
                            ? "New cloud password"
                            : "Cloud password"
                        }
                        hint={
                          mode !== "sign_in"
                            ? "At least 12 characters, including uppercase, lowercase and a number."
                            : undefined
                        }
                      >
                        <input
                          type="password"
                          autoComplete={
                            mode === "sign_in"
                              ? "current-password"
                              : "new-password"
                          }
                          minLength={mode === "sign_in" ? 1 : 12}
                          maxLength={256}
                          required
                          value={password}
                          onChange={(e) => setPassword(e.target.value)}
                        />
                      </Field>
                    )}
                    {["confirm", "reset_password"].includes(mode) && (
                      <Field label="Email code">
                        <input
                          inputMode="numeric"
                          autoComplete="one-time-code"
                          required
                          maxLength={32}
                          value={code}
                          onChange={(e) => setCode(e.target.value)}
                        />
                      </Field>
                    )}
                    <Button type="submit" variant="primary">
                      {busy ? "Working..." : labels[mode]}
                    </Button>
                  </fieldset>
                  <div className="sync-account-links">
                    {Object.keys(labels)
                      .filter((k) => k !== mode && k !== "reset_password")
                      .map((k) => (
                        <Button
                          key={k}
                          disabled={busy}
                          onClick={() => {
                            setMode(k);
                            setPassword("");
                            setCode("");
                          }}
                        >
                          {k === "sign_in"
                            ? "Back to sign in"
                            : k === "sign_up"
                              ? "Create an account"
                              : k === "confirm"
                                ? "I have a confirmation code"
                                : "Forgot password?"}
                        </Button>
                      ))}
                    {mode === "confirm" && (
                      <Button
                        disabled={busy || !email.trim()}
                        onClick={() =>
                          cloud.command({ action: "resend", email })
                        }
                      >
                        Resend confirmation code
                      </Button>
                    )}
                  </div>
                </form>
              </section>
            )}

          <section className="sync-section" aria-labelledby="recovery-heading">
            <div>
              <h2 id="recovery-heading">Recovery copies</h2>
              <p>
                A local copy is saved before cloud records replace this device.
                Restoring a copy creates another backup first.
              </p>
            </div>
            <div className="sync-detail">
              {status.backups.length === 0 ? (
                <p>
                  No recovery copies yet. These are created when a cloud
                  workspace is downloaded.
                </p>
              ) : (
                <ul className="sync-backups">
                  {status.backups.map((backup) => (
                    <li key={backup.id}>
                      <div>
                        <strong>
                          {new Date(backup.created * 1000).toLocaleString()}
                        </strong>
                        <p className="hint">
                          Before replacement at cloud version{" "}
                          {backup.cloud_version}
                        </p>
                      </div>
                      <Button
                        disabled={disabled || status.pending}
                        onClick={() => {
                          if (
                            window.confirm(
                              "Restore this entire local workspace? Current records will be backed up first. The restored copy will have unsynced changes.",
                            )
                          )
                            cloud.command({
                              action: "restore",
                              id: backup.id,
                              local_revision: status.local_revision,
                            });
                        }}
                      >
                        Restore copy
                      </Button>
                    </li>
                  ))}
                </ul>
              )}
              {status.pending && (
                <p className="hint">
                  Retry the pending sync before restoring a copy.
                </p>
              )}
              <p className="hint">
                Recovery copies stay in the same local database. They are not an
                independent backup if this device is lost.
              </p>
            </div>
          </section>
          <p className="sync-footnote">
            Automatic checks run hourly and when you return online or reopen the
            window. They wait while a timer is active or you are entering time
            or editing records. Open Reports, Invoices or this screen to catch
            up. Closing the window is only a best-effort check.
          </p>
        </>
      )}
    </div>
  );
}
