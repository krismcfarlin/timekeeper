import test from "node:test";
import assert from "node:assert/strict";
import { createTimerController } from "./timer-state.js";
import {
  appendImportedTime,
  validateInvoice,
  renderInvoice,
} from "./invoice.js";
import { localDate, startOfPeriod, shiftPeriod } from "./dates.js";

function timerHarness(saved = null) {
  let time = Date.parse("2026-12-04T20:00:00Z");
  let stored = saved;
  const calls = [];
  const api = {
    createTimeEntry: async () => "entry-1",
    updateTimeEntry: async (id, data) => calls.push({ id, ...data }),
  };
  const storage = {
    getItem: () => stored,
    setItem: (_, value) => {
      stored = value;
    },
    removeItem: () => {
      stored = null;
    },
  };
  const make = () => createTimerController({ api, storage, now: () => time });
  return {
    api,
    calls,
    make,
    advance: (ms) => {
      time += ms;
    },
    saved: () => stored,
  };
}

test("paused timer survives reload without counting the interruption", async () => {
  const h = timerHarness(),
    timer = h.make();
  await timer.start("project-1", "", "work");
  h.advance(60000);
  timer.togglePause();
  h.advance(3600000);
  const restored = h.make();
  assert.equal(restored.getSnapshot().timer.paused, true);
  assert.equal(restored.elapsed(), 60);
  restored.togglePause();
  h.advance(30000);
  assert.equal(restored.elapsed(), 90);
});

test("failed timer creation does not create a phantom running timer", async () => {
  const h = timerHarness();
  h.api.createTimeEntry = async () => {
    throw Error("Disk full");
  };
  const timer = h.make();
  assert.equal(await timer.start("project-1"), false);
  assert.equal(timer.getSnapshot().timer, null);
  assert.match(timer.getSnapshot().error, /Disk full/);
  assert.equal(h.saved(), null);
});

test("failed stop preserves frozen work for a later retry", async () => {
  const h = timerHarness(),
    timer = h.make();
  await timer.start("project-1");
  h.advance(90000);
  h.api.updateTimeEntry = async () => {
    throw Error("Locked database");
  };
  assert.equal(await timer.stop(), false);
  assert.ok(h.saved());
  h.advance(3600000);
  const restored = h.make();
  assert.equal(restored.elapsed(), 90);
  h.api.updateTimeEntry = async (id, data) => h.calls.push({ id, ...data });
  assert.equal(await restored.stop(), true);
  assert.equal(h.calls[0].hours, 0.025);
  assert.equal(h.saved(), null);
});

test("legacy saved timers retain their entry and elapsed work", () => {
  const h = timerHarness(
    JSON.stringify({
      entryId: "old",
      projectId: "p",
      startedAt: "2026-12-04T19:58:00Z",
    }),
  );
  assert.equal(h.make().elapsed(), 120);
  assert.equal(h.make().getSnapshot().timer.entryId, "old");
});

test("a recovery-cache failure does not misreport a saved timer as unstarted", async () => {
  let creates = 0;
  const timer = createTimerController({
    api: {
      createTimeEntry: async () => {
        creates++;
        return "entry-1";
      },
    },
    storage: {
      getItem: () => null,
      setItem: () => {
        throw Error("Quota exceeded");
      },
    },
    now: () => Date.parse("2026-12-04T20:00:00Z"),
  });
  assert.equal(await timer.start("p1"), true);
  assert.equal(timer.getSnapshot().timer.entryId, "entry-1");
  assert.match(timer.getSnapshot().error, /recovery/i);
  assert.equal(await timer.start("p1"), false);
  assert.equal(creates, 1);
});

test("local dates and Monday weeks do not use UTC or skip February", () => {
  assert.equal(localDate(new Date(2026, 11, 4, 23, 30)), "2026-12-04");
  assert.equal(
    localDate(startOfPeriod("week", new Date(2026, 11, 6))),
    "2026-11-30",
  );
  assert.equal(
    localDate(shiftPeriod("month", new Date(2026, 0, 31), 1)),
    "2026-02-01",
  );
});

test("invoice import preserves manual rows and rates, skips known sources", () => {
  const manual = {
    _id: "manual",
    description: "Expense",
    quantity: 1,
    unitPrice: 42,
    sourceEntryIds: [],
  };
  const priced = {
    _id: "priced",
    description: "Design",
    quantity: 2,
    unitPrice: 150,
    sourceEntryIds: ["e1"],
  };
  const entries = [
    { id: "e1", project_id: "p", project_name: "Design", hours: 2 },
    { id: "e2", project_id: "p", project_name: "Design", hours: 1.25 },
  ];
  const rows = appendImportedTime([manual, priced], entries);
  assert.deepEqual(rows.slice(0, 2), [manual, priced]);
  assert.equal(rows[2].quantity, 1.25);
  assert.deepEqual(rows[2].sourceEntryIds, ["e2"]);
  assert.deepEqual(appendImportedTime(rows, entries), rows);
});

test("invoice import excludes a timer that has not been stopped and saved", () => {
  const entry = {
    id: "running",
    project_id: "p",
    project_name: "Work",
    hours: 0.001,
    started_at: "2026-12-04T20:00:00Z",
    ended_at: "",
  };
  assert.deepEqual(appendImportedTime([], [entry]), []);
  assert.equal(
    appendImportedTime(
      [],
      [{ ...entry, ended_at: "2026-12-04T21:00:00Z", hours: 1 }],
    ).length,
    1,
  );
});

const valid = {
  invoice_number: "101",
  client_id: "c",
  issue_date: "2026-12-04",
  date_from: "",
  date_to: "",
  discount: 0,
  currency: "USD",
  line_items: [{ description: "Work", quantity: 1, unit_price: 125 }],
};
test("invoice save validation rejects invalid amounts and reversed dates", () => {
  assert.equal(validateInvoice(valid), "");
  for (const discount of [-1, 101, NaN, Infinity])
    assert.match(validateInvoice({ ...valid, discount }), /discount/i);
  assert.match(
    validateInvoice({
      ...valid,
      date_from: "2026-12-05",
      date_to: "2026-12-04",
    }),
    /date/i,
  );
  assert.match(
    validateInvoice({
      ...valid,
      line_items: [{ description: "Work", quantity: -1, unit_price: 1 }],
    }),
    /quantity/i,
  );
  assert.match(validateInvoice({ ...valid, line_items: [] }), /line item/i);
});

test("invoice print respects blank notes and escapes every user text field", () => {
  const html = renderInvoice(
    {
      ...valid,
      notes: "",
      client_name: "<img src=x onerror=alert(1)>",
      subject: "<script>alert(1)</script>",
    },
    valid.line_items,
  );
  assert.ok(!html.includes("<script>"));
  assert.ok(!html.includes("<img"));
  assert.ok(!html.includes("Payment details"));
  assert.ok(html.includes("&lt;img"));
  assert.ok(!html.includes('class="notes"'));
});
