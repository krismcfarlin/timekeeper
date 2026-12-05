import test from "node:test";
import assert from "node:assert/strict";
import { createSyncSchedule } from "./sync-schedule.js";

test("automatic runs defer during editing, active timers, conflicts and sign-out", async () => {
  let calls = 0,
    time = 100000;
  let state = {
    connected: true,
    safeRoute: true,
    timer: false,
    busy: false,
    conflict: false,
  };
  const schedule = createSyncSchedule({
    state: () => state,
    run: async () => ++calls,
    now: () => time,
  });
  for (const blocked of [
    { timer: true },
    { busy: true },
    { conflict: true },
    { connected: false },
    { safeRoute: false },
  ]) {
    const before = state;
    state = { ...before, ...blocked };
    await schedule.request();
    state = before;
  }
  assert.equal(calls, 0);
  await schedule.request();
  assert.equal(calls, 1);
  await schedule.request();
  assert.equal(calls, 1);
  time += 60000;
  await schedule.request();
  assert.equal(calls, 2);
  schedule.stop();
  time += 3600000;
  await schedule.request();
  assert.equal(calls, 2);
});

test("coalesces overlapping requests and handles offline errors without unhandled rejection", async () => {
  let resolve,
    calls = 0;
  const schedule = createSyncSchedule({
    state: () => ({ connected: true, safeRoute: true }),
    run: () => {
      calls++;
      return new Promise((r) => {
        resolve = r;
      });
    },
  });
  const first = schedule.request();
  await schedule.request();
  assert.equal(calls, 1);
  resolve();
  await first;
  const failing = createSyncSchedule({
    state: () => ({ connected: true, safeRoute: true }),
    run: async () => {
      throw Error("offline");
    },
  });
  await assert.doesNotReject(failing.request());
});
