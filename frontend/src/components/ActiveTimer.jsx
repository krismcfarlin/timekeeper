import {
  useEffect,
  useEffectEvent,
  useState,
  useSyncExternalStore,
} from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { client } from "../lib/client";
import { createTimerController } from "../lib/timer-state";
import { TimerContext, useActiveTimer } from "../lib/timer-context";
import { Button, ErrorMessage } from "./ui";

function elapsedLabel(seconds) {
  return [
    Math.floor(seconds / 3600),
    Math.floor(seconds / 60) % 60,
    seconds % 60,
  ]
    .map((v) => String(v).padStart(2, "0"))
    .join(":");
}

export function TimerProvider({ children }) {
  const qc = useQueryClient();
  const [controller] = useState(() =>
    createTimerController({ api: client, storage: localStorage }),
  );
  const snapshot = useSyncExternalStore(
    controller.subscribe,
    controller.getSnapshot,
  );
  const [, tick] = useState(0);
  const elapsed = controller.elapsed();
  const { data: projects = [] } = useQuery({
    queryKey: ["projects", "including-inactive"],
    queryFn: () => client.listProjects({ includeInactive: true }),
  });
  const project = projects.find((p) => p.id === snapshot.timer?.projectId);
  useEffect(() => {
    if (!snapshot.timer || snapshot.timer.paused) return;
    const interval = setInterval(() => tick((n) => n + 1), 1000);
    return () => clearInterval(interval);
  }, [snapshot.timer]);

  async function stop() {
    const saved = await controller.stop();
    if (saved) qc.invalidateQueries({ queryKey: ["week_entries"] });
    if (saved) qc.invalidateQueries({ queryKey: ["report_entries"] });
    return saved;
  }
  const onTrayAction = useEffectEvent((payload) => {
    if (payload === "toggle") controller.togglePause();
    if (payload === "stop") stop();
  });
  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    const unlisten = listen("tray-action", (event) =>
      onTrayAction(event.payload),
    );
    return () => {
      unlisten.then((fn) => fn()).catch(() => {});
    };
  }, []);
  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    invoke("update_tray_title", {
      client: project?.client_name || project?.name || "",
      elapsed: elapsedLabel(elapsed),
      running: Boolean(snapshot.timer),
      paused: Boolean(snapshot.timer?.paused),
    }).catch(() => {});
  }, [elapsed, snapshot.timer, project]);
  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    invoke("update_tray_menu", {
      running: Boolean(snapshot.timer),
      paused: Boolean(snapshot.timer?.paused),
    }).catch(() => {});
  }, [snapshot.timer]);

  async function start(projectId, taskId, notes) {
    const saved = await controller.start(projectId, taskId, notes);
    if (saved) qc.invalidateQueries({ queryKey: ["week_entries"] });
    return saved;
  }
  return (
    <TimerContext.Provider
      value={{
        ...snapshot,
        elapsed,
        project,
        start,
        stop,
        togglePause: controller.togglePause,
      }}
    >
      {children}
    </TimerContext.Provider>
  );
}

export function ActiveTimer() {
  const { timer, elapsed, busy, error, project, stop, togglePause } =
    useActiveTimer();
  return (
    <>
      {timer && (
        <section className="active-timer" aria-label="Active timer">
          <div>
            <p>
              {timer.paused ? "Timer paused" : "Tracking now"}
              {project ? ` · ${project.name}` : ""}
            </p>
            <strong className="elapsed">{elapsedLabel(elapsed)}</strong>
          </div>
          <div className="actions">
            <Button
              disabled={Boolean(busy)}
              onClick={togglePause}
              icon={timer.paused ? "play" : "pause"}
            >
              {timer.paused ? "Resume" : "Pause"}
            </Button>
            <Button disabled={Boolean(busy)} onClick={stop} icon="stop">
              {busy === "saving" ? "Saving..." : "Stop & save"}
            </Button>
          </div>
        </section>
      )}
      <ErrorMessage error={error} />
    </>
  );
}
