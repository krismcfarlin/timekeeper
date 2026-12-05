import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { client } from "../lib/client";
import { Button, ErrorMessage, Field, Icon } from "../components/ui";

export default function Login() {
  const [password, setPassword] = useState(""),
    [error, setError] = useState("");
  const [pending, setPending] = useState(false),
    [visible, setVisible] = useState(false);
  const navigate = useNavigate(),
    qc = useQueryClient();
  const status = useQuery({
    queryKey: ["auth-status"],
    queryFn: () => client.authStatus(),
  });
  const isSetup = status.data && !status.data.initialized;
  async function submit(event) {
    event.preventDefault();
    setError("");
    setPending(true);
    try {
      if (isSetup) await client.setupOwnerPassword(password);
      else await client.login(password);
      await qc.invalidateQueries({ queryKey: ["auth-status"] });
      navigate("/timer", { replace: true });
    } catch (err) {
      setError(err?.message || String(err));
    } finally {
      setPending(false);
    }
  }
  return (
    <div className="login-screen">
      <section className="login-story">
        <div className="brand">
          <span className="brand-mark">
            <Icon name="timer" />
          </span>
          timekeeper
        </div>
        <div>
          <h2>Make room for good work.</h2>
          <p>
            Your time, projects and invoices. Together in a quieter workspace.
          </p>
        </div>
        <p>Private work. Stored on your device.</p>
      </section>
      <main className="login-form">
        <div>
          <h1>{isSetup ? "Your workspace starts here." : "Welcome back."}</h1>
          <p className="subtitle">
            {isSetup
              ? "Create a local password for this device."
              : "Unlock your local workspace to continue."}
          </p>
          <ErrorMessage error={status.error} retry={() => status.refetch()} />
          <ErrorMessage error={error} />
          <form onSubmit={submit}>
            <Field
              label="Password"
              hint={
                isSetup
                  ? "Use at least 4 characters. Keep your password somewhere safe; there is no cloud reset yet."
                  : "Your account and time records stay on this device."
              }
            >
              <input
                type={visible ? "text" : "password"}
                autoComplete={isSetup ? "new-password" : "current-password"}
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                minLength={4}
                required
                disabled={pending}
              />
            </Field>
            <Button
              variant="quiet"
              onClick={() => setVisible((v) => !v)}
              aria-pressed={visible}
            >
              {visible ? "Hide password" : "Show password"}
            </Button>
            <Button
              variant="primary"
              type="submit"
              disabled={pending || status.isPending || status.isError}
            >
              {pending ? "Opening..." : isSetup ? "Create password" : "Sign in"}
            </Button>
          </form>
          <p className="hint">
            You stay signed in until you choose Sign out. Cloud sync is not
            enabled.
          </p>
        </div>
      </main>
    </div>
  );
}
