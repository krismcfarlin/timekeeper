import { localDate } from "./dates.js";

export const TIMER_KEY = "timekeeper_active_timer";

export function createTimerController({ api, storage, now = Date.now }) {
  const listeners = new Set();
  let timer = null;
  try {
    const saved = JSON.parse(storage.getItem(TIMER_KEY));
    if (
      saved?.entryId &&
      saved.projectId &&
      Number.isFinite(Date.parse(saved.startedAt))
    ) {
      timer = {
        ...saved,
        paused: Boolean(saved.paused),
        seconds:
          Number.isFinite(saved.seconds) && saved.seconds >= 0
            ? saved.seconds
            : 0,
        resumedAt: Number.isFinite(saved.resumedAt)
          ? saved.resumedAt
          : Date.parse(saved.startedAt),
      };
    }
  } catch {
    /* A broken local cache must not prevent access to the database. */
  }
  let snapshot = { timer, busy: "", error: "" };
  function emit(changes) {
    snapshot = { ...snapshot, ...changes };
    listeners.forEach((listener) => listener());
  }
  function persist(value) {
    if (value) storage.setItem(TIMER_KEY, JSON.stringify(value));
    else storage.removeItem(TIMER_KEY);
  }
  function elapsed() {
    const t = snapshot.timer;
    return t
      ? t.seconds +
          (t.paused ? 0 : Math.max(0, Math.floor((now() - t.resumedAt) / 1000)))
      : 0;
  }
  return {
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    getSnapshot: () => snapshot,
    elapsed,
    async start(projectId, taskId = "", notes = "") {
      if (snapshot.timer || snapshot.busy || !projectId) return false;
      emit({ busy: "starting", error: "" });
      const startedAt = new Date(now()).toISOString();
      try {
        const entryId = await api.createTimeEntry({
          project: projectId,
          task: taskId || null,
          notes,
          date: localDate(new Date(startedAt)),
          hours: 0.001,
          started_at: startedAt,
          ended_at: "",
        });
        const next = {
          entryId,
          projectId,
          taskId,
          notes,
          startedAt,
          resumedAt: Date.parse(startedAt),
          seconds: 0,
          paused: false,
        };
        // Retain the entry identity even if the recovery cache cannot be written.
        emit({ timer: next });
        try {
          persist(next);
        } catch {
          emit({
            error:
              "Timer started, but recovery storage is unavailable. Keep the app open until you stop and save your time.",
          });
        }
        return true;
      } catch (error) {
        emit({
          error: `Could not start timer: ${error?.message || String(error)}`,
        });
        return false;
      } finally {
        emit({ busy: "" });
      }
    },
    togglePause() {
      if (!snapshot.timer || snapshot.busy) return;
      const next = {
        ...snapshot.timer,
        seconds: elapsed(),
        resumedAt: now(),
        paused: !snapshot.timer.paused,
        endedAt: undefined,
      };
      emit({ timer: next, error: "" });
      try {
        persist(next);
      } catch {
        emit({
          error:
            "Could not save timer recovery state. Keep the app open and save your time.",
        });
      }
    },
    async stop() {
      if (!snapshot.timer) return true;
      if (snapshot.busy) return false;
      const frozen = {
        ...snapshot.timer,
        seconds: elapsed(),
        paused: true,
        endedAt: snapshot.timer.endedAt || new Date(now()).toISOString(),
      };
      emit({ timer: frozen, busy: "saving", error: "" });
      try {
        persist(frozen);
        await api.updateTimeEntry(frozen.entryId, {
          hours: Math.max(0.001, frozen.seconds / 3600),
          ended_at: frozen.endedAt,
        });
        persist(null);
        emit({ timer: null });
        return true;
      } catch (error) {
        emit({
          error: `Could not save timer. Your time is kept here; retry Stop & save. ${error?.message || String(error)}`,
        });
        return false;
      } finally {
        emit({ busy: "" });
      }
    },
  };
}
