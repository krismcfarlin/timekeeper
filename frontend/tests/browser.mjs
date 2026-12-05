import { chromium } from "playwright";
import assert from "node:assert/strict";
import { mkdir, writeFile } from "node:fs/promises";
import { resolve } from "node:path";
import { fixture } from "./fixture.mjs";

const origin = process.env.TEST_ORIGIN || "http://127.0.0.1:47174";
const output = resolve(
  process.env.TEST_OUTPUT || "../../.context/timekeeper-implementation",
);
await mkdir(output, { recursive: true });
const browser = await chromium.launch({ headless: true });
const errors = [],
  checks = [];

try {
  for (const [device, width, height] of [
    ["desktop", 1440, 1000],
    ["tablet", 834, 1112],
    ["phone", 390, 844],
  ]) {
    const context = await browser.newContext({
      viewport: { width, height },
      timezoneId: "America/Vancouver",
    });
    await context.addInitScript(fixture);
    const page = await context.newPage();
    page.on("pageerror", (error) => errors.push(error.message));
    await page.route("**/*", (route) =>
      new URL(route.request().url()).origin === origin
        ? route.continue()
        : route.abort(),
    );
    for (const path of [
      "/timer",
      "/clients",
      "/projects",
      "/reports",
      "/reports?period=month",
      "/reports?period=year",
      "/reports?detail=1",
      "/clients?new=1",
      "/projects?new=1",
      "/invoices",
      "/invoices/new",
      "/invoices/i1",
      "/sync",
      "/login",
    ]) {
      await page.goto(origin + path);
      await page.getByRole("heading", { level: 1 }).waitFor();
      await page.evaluate(() => document.fonts.ready);
      await page.waitForTimeout(150);
      if (path === "/clients?new=1")
        await page
          .getByRole("button", { name: "New client", exact: true })
          .click();
      if (path === "/projects?new=1")
        await page
          .getByRole("button", { name: "New project", exact: true })
          .click();
      if (path === "/reports?detail=1")
        await page.locator(".report-client").first().click();
      const metrics = await page.evaluate(() => ({
        width: innerWidth,
        scroll: document.documentElement.scrollWidth,
        unlabelled: [
          ...document.querySelectorAll("input,select,textarea"),
        ].filter((e) => !e.labels?.length && !e.getAttribute("aria-label"))
          .length,
      }));
      assert.ok(
        metrics.scroll <= width,
        `${device} ${path} overflow: ${metrics.scroll}`,
      );
      assert.equal(metrics.unlabelled, 0, `${device} ${path} missing labels`);
      checks.push({ device, path, ...metrics });
      await page.screenshot({
        path: resolve(
          output,
          `${device}-${path.slice(1).replace(/[^a-z0-9-]/gi, "-")}.png`,
        ),
        fullPage: true,
      });
    }
    await context.close();
  }
  const context = await browser.newContext({
    viewport: { width: 1440, height: 1000 },
    timezoneId: "America/Vancouver",
  });
  await context.addInitScript(fixture);
  const page = await context.newPage();
  page.setDefaultTimeout(10000);
  page.on("pageerror", (error) => errors.push(error.message));
  console.log("Layout checks passed; testing entry save recovery");
  await page.goto(origin + "/timer");
  await page.getByLabel("Project", { exact: true }).selectOption("p1");
  await page.getByLabel("Hours", { exact: true }).fill("1.25");
  await page.getByLabel("Notes", { exact: true }).fill("New test entry");
  await page.evaluate(() => (window.__qa.failure = "create_time_entry"));
  await page.getByRole("button", { name: "Add entry", exact: true }).click();
  await page
    .getByRole("alert")
    .filter({ hasText: "Synthetic database failure" })
    .waitFor();
  assert.equal(
    await page.getByLabel("Notes", { exact: true }).inputValue(),
    "New test entry",
  );
  await page.evaluate(() => (window.__qa.failure = ""));
  await page.getByRole("button", { name: "Add entry", exact: true }).click();
  await page.getByText("Time entry saved.", { exact: true }).waitFor();
  console.log("Testing timer restoration and stop recovery");
  await page.getByLabel("Project", { exact: true }).selectOption("p1");
  await page.getByRole("button", { name: "Start timer", exact: true }).click();
  await page.getByRole("button", { name: "Pause", exact: true }).waitFor();
  await page.evaluate(() => window.__qa.advance(60000));
  await page.getByRole("button", { name: "Pause", exact: true }).click();
  await page.reload();
  await page.getByText("Timer paused", { exact: false }).waitFor();
  assert.equal(await page.locator(".elapsed").textContent(), "00:01:00");
  await page.getByRole("link", { name: "Clients", exact: true }).click();
  await page.getByText("Timer paused", { exact: false }).waitFor();
  await page.evaluate(() => (window.__qa.failure = "update_time_entry"));
  await page.getByRole("button", { name: "Stop & save", exact: true }).click();
  await page
    .getByRole("alert")
    .filter({ hasText: "Your time is kept here" })
    .waitFor();
  assert.ok(
    await page.evaluate(() => localStorage.getItem("timekeeper_active_timer")),
  );
  await page.evaluate(() => (window.__qa.failure = ""));
  await page.getByRole("button", { name: "Stop & save", exact: true }).click();
  await page.locator(".active-timer").waitFor({ state: "detached" });
  console.log("Testing invoice import, validation and navigation protection");
  await page.goto(origin + "/invoices/i1");
  await page.getByLabel("Item 1: description", { exact: true }).waitFor();
  await page.getByRole("button", { name: "Import time", exact: true }).click();
  await page.getByLabel("Item 2: description", { exact: true }).waitFor();
  assert.equal(
    await page.getByLabel("Item 1 unit price", { exact: true }).inputValue(),
    "125",
  );
  await page.getByRole("button", { name: "Import time", exact: true }).click();
  await page
    .getByText("No additional uninvoiced entries", { exact: false })
    .waitFor();
  assert.equal(await page.locator(".invoice-line").count(), 2);
  await page.getByLabel("Discount (%)", { exact: true }).fill("150");
  await page.getByRole("button", { name: "Save invoice", exact: true }).click();
  await page.getByRole("alert").filter({ hasText: "Discount must" }).waitFor();
  assert.equal(
    await page.evaluate(
      () =>
        window.__qa.calls.filter((c) => c.command === "save_invoice").length,
    ),
    0,
  );
  await page.getByLabel("Discount (%)", { exact: true }).fill("0");
  await page.evaluate(() => (window.__qa.failure = "save_invoice"));
  await page.getByRole("button", { name: "Save invoice", exact: true }).click();
  await page
    .getByRole("alert")
    .filter({ hasText: "Your edits are still here" })
    .waitFor();
  assert.equal(await page.locator(".invoice-line").count(), 2);
  await page.evaluate(() => (window.__qa.failure = ""));
  await page.getByRole("button", { name: "Print / PDF", exact: true }).click();
  const html = await page.evaluate(() => window.__qa.print);
  assert.ok(!html.includes("Payment details"));
  assert.ok(!html.includes('class="notes"'));
  await page.getByRole("button", { name: "Save invoice", exact: true }).click();
  await page.getByText("Invoice saved.", { exact: true }).waitFor();
  await page
    .getByLabel("Notes (optional, printed exactly as entered)", { exact: true })
    .fill("Unsaved note");
  await page.getByRole("link", { name: "Clients", exact: true }).click();
  await page
    .getByRole("dialog", { name: "Discard invoice changes?" })
    .waitFor();
  await page.getByRole("button", { name: "Keep editing", exact: true }).click();
  assert.ok(page.url().includes("/invoices/i1"));
  await page.getByRole("link", { name: "Projects", exact: true }).click();
  await page
    .getByRole("button", { name: "Discard changes", exact: true })
    .click();
  await page
    .getByLabel("New task for Website redesign", { exact: true })
    .fill("Continuous typing");
  await page.getByRole("button", { name: "Add task", exact: true }).click();
  await page.getByText("Continuous typing", { exact: true }).waitFor();
  await page.getByRole("button", { name: "Sign out", exact: true }).click();
  await page
    .getByRole("heading", { name: "Welcome back.", exact: true })
    .waitFor();
  await page
    .getByLabel("Password", { exact: true })
    .fill("fixture-only-password");
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await page
    .getByRole("heading", { name: "Your time, well spent.", exact: true })
    .waitFor();
  console.log(
    "Testing cloud account, explicit conflict and backup recovery UI",
  );
  await page.goto(origin + "/sync");
  await page
    .getByText("Cloud sync is not configured in this build.", { exact: true })
    .waitFor();
  assert.equal(
    await page
      .getByRole("button", { name: "Connect account", exact: true })
      .count(),
    0,
  );
  await page.evaluate(() => {
    window.__qa.cloud.configured = true;
  });
  await page.getByRole("link", { name: "Time", exact: true }).click();
  await page
    .getByRole("link", { name: "Stored on this device", exact: true })
    .click();
  await page
    .getByLabel("Cloud email", { exact: true })
    .fill("fixture@example.com");
  await page
    .getByRole("button", { name: "Create an account", exact: true })
    .click();
  await page
    .getByLabel("Cloud password", { exact: true })
    .fill("FixtureOnly123!");
  await page
    .getByRole("button", { name: "Create cloud account", exact: true })
    .click();
  await page.getByLabel("Email code", { exact: true }).fill("123456");
  await page
    .getByRole("button", { name: "Confirm email", exact: true })
    .click();
  await page
    .getByLabel("Cloud password", { exact: true })
    .fill("FixtureOnly123!");
  await page
    .getByRole("button", { name: "Connect account", exact: true })
    .click();
  await page
    .getByRole("button", { name: "Check for updates", exact: true })
    .waitFor();
  assert.equal(
    await page.getByLabel("Cloud password", { exact: true }).count(),
    0,
  );
  await page.evaluate(() => {
    window.__qa.cloudOutcome = {
      kind: "conflict",
      local_revision: 2,
      cloud_version: 1,
      local_records: 6,
      cloud_records: 12,
    };
  });
  await page
    .getByRole("button", { name: "Check for updates", exact: true })
    .click();
  await page
    .getByRole("heading", { name: "Choose the workspace to keep", exact: true })
    .waitFor();
  await page.screenshot({
    path: resolve(output, "desktop-sync-conflict.png"),
    fullPage: true,
  });
  await page.setViewportSize({ width: 390, height: 844 });
  assert.ok(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
  );
  await page.screenshot({
    path: resolve(output, "phone-sync-conflict.png"),
    fullPage: true,
  });
  await page.setViewportSize({ width: 1440, height: 1000 });
  assert.equal(
    await page.evaluate(
      () => window.__qa.calls.filter((c) => c.args?.request?.choice).length,
    ),
    0,
  );
  page.once("dialog", (d) => d.accept());
  await page
    .getByRole("button", { name: "Use cloud copy", exact: true })
    .click();
  await page
    .getByText("Cloud copy saved to this device.", { exact: true })
    .waitFor();
  await page
    .getByRole("button", { name: "Restore copy", exact: true })
    .waitFor();
  page.once("dialog", (d) => d.accept());
  await page.getByRole("button", { name: "Restore copy", exact: true }).click();
  await page
    .getByText(
      "Backup restored on this device. Check for updates before syncing it.",
      { exact: true },
    )
    .waitFor();
  page.once("dialog", (d) => d.accept());
  await page.getByRole("button", { name: "Disconnect", exact: true }).click();
  await page
    .getByRole("button", { name: "Connect account", exact: true })
    .waitFor();
  assert.ok(
    !(
      await page.evaluate(() =>
        JSON.stringify({
          local: { ...localStorage },
          session: { ...sessionStorage },
        }),
      )
    ).includes("FixtureOnly123!"),
  );
  console.log("Testing timer deferral and offline sync recovery");
  await page.getByRole("link", { name: "Time", exact: true }).click();
  await page.getByLabel("Project", { exact: true }).selectOption("p1");
  await page.getByRole("button", { name: "Start timer", exact: true }).click();
  await page.getByRole("button", { name: "Pause", exact: true }).waitFor();
  await page.evaluate(() => {
    window.__qa.cloud.connected = true;
  });
  const syncCount = await page.evaluate(
    () =>
      window.__qa.calls.filter((c) => c.args?.request?.action === "sync")
        .length,
  );
  await page
    .getByRole("link", { name: "Stored on this device", exact: true })
    .click();
  await page
    .getByText(
      "Stop and save your timer before syncing or restoring a backup.",
      { exact: true },
    )
    .waitFor();
  assert.equal(
    await page
      .getByRole("button", { name: "Check for updates", exact: true })
      .isDisabled(),
    true,
  );
  assert.equal(
    await page.evaluate(
      () =>
        window.__qa.calls.filter((c) => c.args?.request?.action === "sync")
          .length,
    ),
    syncCount,
  );
  await page.getByRole("button", { name: "Stop & save", exact: true }).click();
  await page.locator(".active-timer").waitFor({ state: "detached" });
  await page.evaluate(() => {
    window.__qa.failure = "cloud_command";
  });
  await page
    .getByRole("button", { name: "Check for updates", exact: true })
    .click();
  await page
    .getByRole("alert")
    .filter({ hasText: "Synthetic database failure" })
    .waitFor();
  await page.evaluate(() => {
    window.__qa.failure = "";
    window.__qa.cloudOutcome = null;
  });
  await page
    .getByRole("button", { name: "Check for updates", exact: true })
    .click();
  await page
    .getByText("Your workspace is up to date.", { exact: true })
    .waitFor();
  assert.deepEqual(errors, []);
  await writeFile(
    resolve(output, "verification.json"),
    JSON.stringify(
      {
        passed: true,
        layoutChecks: checks,
        interactions: [
          "failed manual save recovery",
          "successful entry save",
          "timer paused reload",
          "cross-page timer",
          "failed stop recovery",
          "stop retry",
          "invoice import preservation/deduplication",
          "invalid invoice rejection",
          "invoice save recovery",
          "blank notes print",
          "unsaved navigation protection",
          "task creation",
          "cloud signup/confirmation/sign-in",
          "explicit whole-workspace conflict choice",
          "local backup restoration",
          "cloud disconnect preserves workspace binding",
          "active timer defers cloud sync",
          "offline sync recovery",
        ],
        errors,
      },
      null,
      2,
    ),
  );
  console.log(JSON.stringify({ passed: true, renders: checks.length, errors }));
  await context.close();
} finally {
  await browser.close();
}
