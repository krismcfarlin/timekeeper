import { useState } from "react";
import { Outlet, NavLink, useNavigate, useLocation } from "react-router-dom";
import { useQueryClient } from "@tanstack/react-query";
import { client } from "../lib/client";
import { ActiveTimer, TimerProvider } from "./ActiveTimer";
import { useActiveTimer } from "../lib/timer-context";
import { Button, ErrorMessage, Icon } from "./ui";
import { CloudSyncProvider } from "./CloudSync";
import { useCloudSync } from "../lib/cloud-context";

const navItems = [
  { to: "/timer", label: "Time", icon: "timer" },
  { to: "/clients", label: "Clients", icon: "clients" },
  { to: "/projects", label: "Projects", icon: "projects" },
  { to: "/reports", label: "Reports", icon: "reports" },
  { to: "/invoices", label: "Invoices", icon: "invoices" },
];
function Workspace() {
  const navigate = useNavigate(),
    qc = useQueryClient(),
    active = useActiveTimer();
  const cloud = useCloudSync();
  const { pathname } = useLocation();
  const [error, setError] = useState(""),
    [leaving, setLeaving] = useState(false);
  async function logout() {
    if (
      active.timer &&
      !window.confirm("Save and stop your running timer before signing out?")
    )
      return;
    setLeaving(true);
    setError("");
    try {
      if (active.timer && !(await active.stop())) return;
      cloud.pauseForLogout();
      await client.logout();
      qc.clear();
      navigate("/login");
    } catch (err) {
      cloud.resumeAfterFailedLogout();
      setError(err?.message || String(err));
    } finally {
      setLeaving(false);
    }
  }
  return (
    <div className="app-shell">
      <a href="#main" className="skip-link">
        Skip to content
      </a>
      <aside className="sidebar">
        <NavLink to="/timer" className="brand">
          <span className="brand-mark">
            <Icon name="timer" />
          </span>
          timekeeper
        </NavLink>
        <nav aria-label="Main navigation">
          {navItems.map(({ to, label, icon }) => (
            <NavLink
              key={to}
              to={to}
              className={({ isActive }) => (isActive ? "active" : "")}
            >
              <Icon name={icon} />
              <span>{label}</span>
            </NavLink>
          ))}
        </nav>
        <div className="sidebar-footer">
          <p>
            A little less admin.
            <br />
            More time for your work.
          </p>
          <Button
            icon="logout"
            variant="sidebar-signout"
            onClick={logout}
            disabled={leaving || Boolean(active.busy)}
          >
            {leaving ? "Signing out..." : "Sign out"}
          </Button>
        </div>
      </aside>
      <div className="workspace-shell">
        <header className="topbar">
          <strong>Personal workspace</strong>
          <div className="actions">
            <NavLink to="/sync" className="local-state sync-link">
              <Icon name="check" />
              {cloud.busy
                ? "Checking sync..."
                : cloud.outcome?.kind === "conflict"
                  ? "Sync needs a choice"
                  : cloud.status?.connected
                    ? "Account & sync"
                    : "Stored on this device"}
            </NavLink>
            <Button
              className="mobile-signout"
              onClick={logout}
              disabled={leaving || Boolean(active.busy)}
              aria-label="Sign out"
            >
              <Icon name="logout" />
            </Button>
          </div>
        </header>
        <main id="main" tabIndex={-1}>
          <ErrorMessage error={error} />
          <ActiveTimer />
          {cloud.outcome?.kind === "conflict" && pathname !== "/sync" && (
            <p className="sync-banner" role="status">
              Both copies have changes.{" "}
              <NavLink to="/sync">Choose which workspace to keep</NavLink>.
            </p>
          )}
          {(cloud.error || cloud.status?.credential_error) && (
            <p className="sync-banner" role="status">
              Cloud sync needs attention. Local work is safe.{" "}
              <NavLink to="/sync">Review sync</NavLink>.
            </p>
          )}
          {cloud.blocksEditor ? (
            <p role="status" className="empty">
              Finishing the sync check before opening your editing screen...
            </p>
          ) : (
            <Outlet />
          )}
        </main>
      </div>
    </div>
  );
}
export default function Layout() {
  return (
    <TimerProvider>
      <CloudSyncProvider>
        <Workspace />
      </CloudSyncProvider>
    </TimerProvider>
  );
}
