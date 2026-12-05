import { useEffect, useEffectEvent, useRef, useState } from "react";
import { useLocation } from "react-router-dom";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { client } from "../lib/client";
import { createSyncSchedule } from "../lib/sync-schedule";
import { useActiveTimer } from "../lib/timer-context";
import { CloudContext } from "../lib/cloud-context";

// These screens have no unsaved business-record forms. Other routes defer automatic pulls.
const safeRoutes = new Set(["/sync", "/reports", "/invoices"]);

export function CloudSyncProvider({ children }) {
  const qc = useQueryClient(),
    { pathname } = useLocation(),
    active = useActiveTimer();
  const timerActive = Boolean(active.timer);
  const query = useQuery({
    queryKey: ["cloud-status"],
    queryFn: async () => (await client.cloud()).status,
    refetchOnWindowFocus: false,
    retry: false,
  });
  const [busy, setBusy] = useState(false),
    [error, setError] = useState(""),
    [message, setMessage] = useState("");
  const [outcome, setOutcome] = useState(null),
    [checkedAt, setCheckedAt] = useState(null);
  const inFlight = useRef(false),
    stopped = useRef(false),
    scheduler = useRef(null);

  async function command(request) {
    if (inFlight.current || stopped.current) return null;
    if (
      (request.action === "sync" || request.action === "restore") &&
      (active.timer || active.busy)
    ) {
      setError("Stop and save your timer before syncing or restoring records.");
      return null;
    }
    inFlight.current = true;
    setBusy(true);
    setError("");
    setMessage("");
    try {
      const reply = await client.cloud(request);
      qc.setQueryData(["cloud-status"], reply.status);
      setMessage(reply.message);
      if (request.action === "sync") {
        setOutcome(reply.outcome);
        setCheckedAt(new Date());
      }
      if (request.action === "disconnect" || request.action === "restore")
        setOutcome(null);
      if (
        reply.outcome?.kind === "downloaded" ||
        request.action === "restore"
      ) {
        await qc.invalidateQueries({
          predicate: (q) =>
            !["cloud-status", "auth-status"].includes(q.queryKey[0]),
        });
      }
      return reply;
    } catch (e) {
      setError(e?.message || String(e));
      if (request.action === "sync" || request.action === "restore") {
        await qc.invalidateQueries({
          predicate: (q) => q.queryKey[0] !== "auth-status",
        });
      }
      return null;
    } finally {
      inFlight.current = false;
      setBusy(false);
    }
  }

  const currentState = useEffectEvent(() => ({
    connected: query.data?.connected,
    safeRoute: safeRoutes.has(pathname),
    timer: timerActive,
    busy: inFlight.current || Boolean(active.busy) || stopped.current,
    conflict: outcome?.kind === "conflict",
  }));
  const automaticRun = useEffectEvent(() =>
    command({ action: "sync", choice: null }),
  );
  useEffect(() => {
    const schedule = createSyncSchedule({
      state: () => currentState(),
      run: () => automaticRun(),
    });
    scheduler.current = schedule;
    const wake = () => {
      if (document.visibilityState !== "hidden") schedule.request();
    };
    const interval = setInterval(() => schedule.request(), 60 * 60 * 1000);
    window.addEventListener("online", wake);
    window.addEventListener("focus", wake);
    document.addEventListener("visibilitychange", wake);
    let removeNative;
    if ("__TAURI_INTERNALS__" in window)
      removeNative = listen("sync-before-hide", () => schedule.request());
    return () => {
      schedule.stop();
      scheduler.current = null;
      clearInterval(interval);
      window.removeEventListener("online", wake);
      window.removeEventListener("focus", wake);
      document.removeEventListener("visibilitychange", wake);
      removeNative?.then((fn) => fn()).catch(() => {});
    };
  }, []);
  const routeCheck = useEffectEvent(() => scheduler.current?.request());
  useEffect(() => {
    routeCheck();
  }, [pathname, query.data?.connected, timerActive, active.busy]);

  return (
    <CloudContext.Provider
      value={{
        status: query.data,
        loading: query.isPending,
        busy,
        error: error || query.error,
        message,
        outcome,
        checkedAt,
        command,
        refresh: query.refetch,
        blocksEditor: busy && !safeRoutes.has(pathname),
        pauseForLogout: () => {
          stopped.current = true;
        },
        resumeAfterFailedLogout: () => {
          stopped.current = false;
        },
      }}
    >
      {children}
    </CloudContext.Provider>
  );
}
