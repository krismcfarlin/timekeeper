export function createSyncSchedule({ state, run, now = Date.now }) {
  let running = false,
    stopped = false,
    lastAttempt = -Infinity;
  return {
    async request() {
      const s = state();
      if (
        stopped ||
        running ||
        !s.connected ||
        !s.safeRoute ||
        s.timer ||
        s.busy ||
        s.conflict ||
        now() - lastAttempt < 60000
      )
        return;
      running = true;
      lastAttempt = now();
      try {
        await run();
      } catch {
        /* The sync controller owns the visible error and retry. */
      } finally {
        running = false;
      }
    },
    stop() {
      stopped = true;
    },
  };
}
