import { chromium } from "playwright";
import assert from "node:assert/strict";
import { mkdir } from "node:fs/promises";
import { resolve } from "node:path";
import { fixture } from "./fixture.mjs";

const origin = process.env.TEST_ORIGIN || "http://localhost:47173";
const output = resolve(
  process.env.TEST_OUTPUT || "../../.context/timekeeper-capture",
);
await mkdir(output, { recursive: true });
const browser = await chromium.launch();
const errors = [];
try {
  for (const [name, width, height] of [
    ["iphone-se", 375, 667],
    ["iphone", 390, 844],
    ["iphone-large", 430, 932],
    ["ipad", 834, 1112],
    ["desktop", 1440, 1000],
  ]) {
    const phone = width <= 700;
    const context = await browser.newContext({
      viewport: { width, height },
      timezoneId: "America/Vancouver",
      isMobile: phone,
      hasTouch: phone,
      deviceScaleFactor: 1,
    });
    await context.addInitScript(fixture);
    const page = await context.newPage();
    page.setDefaultTimeout(5000);
    page.on("pageerror", (e) => errors.push(e.message));
    await page.goto(origin + "/timer");
    await page
      .getByRole("button", { name: "Add project", exact: true })
      .waitFor();
    await page.getByLabel("Project", { exact: true }).selectOption("p1");
    await page.getByLabel("Hours", { exact: true }).fill("1.25");
    if (phone) {
      assert.equal(await page.locator(".time-entry").isVisible(), false);
      const bounds = await page
        .getByRole("button", { name: "Add entry", exact: true })
        .boundingBox();
      const nav = await page.locator(".sidebar").boundingBox();
      assert.ok(
        bounds.y + bounds.height <= nav.y,
        `${name}: capture action above navigation`,
      );
      assert.ok(
        await page.evaluate(
          () => document.documentElement.scrollHeight <= innerHeight + 1,
        ),
        `${name}: default capture fits without scrolling`,
      );
      await page
        .getByRole("button", { name: "Add notes", exact: true })
        .click();
    }
    await page.getByLabel("Notes", { exact: true }).fill("Keep this draft");
    await page
      .getByRole("button", { name: "Add project", exact: true })
      .click();
    await page.getByLabel("Project name", { exact: true }).fill("New project");
    await page.getByLabel("Client", { exact: true }).selectOption("c1");
    if (phone)
      await page.screenshot({
        path: resolve(output, `${name}-add-project.png`),
        fullPage: true,
      });
    await page.evaluate(() => (window.__qa.failure = "create_project"));
    await page
      .getByRole("button", { name: "Save project", exact: true })
      .click();
    await page
      .getByRole("alert")
      .filter({ hasText: "Synthetic database failure" })
      .waitFor();
    assert.equal(
      await page.getByLabel("Project name", { exact: true }).inputValue(),
      "New project",
    );
    await page.evaluate(() => (window.__qa.failure = ""));
    await page
      .getByRole("button", { name: "Save project", exact: true })
      .click();
    await page.waitForFunction(() =>
      document
        .querySelector(".capture-project select")
        ?.selectedOptions[0]?.textContent.includes("New project"),
    );
    assert.equal(
      await page.getByLabel("Hours", { exact: true }).inputValue(),
      "1.25",
    );
    assert.equal(
      await page.getByLabel("Notes", { exact: true }).inputValue(),
      "Keep this draft",
    );
    await page.getByRole("button", { name: "Add task", exact: true }).click();
    await page.getByLabel("Task name", { exact: true }).fill("New task");
    await page
      .locator(".capture-form")
      .evaluate((form) =>
        form.dispatchEvent(
          new Event("submit", { bubbles: true, cancelable: true }),
        ),
      );
    assert.equal(
      await page.evaluate(
        () =>
          window.__qa.calls.filter((c) => c.command === "create_time_entry")
            .length,
      ),
      0,
      "quick-add blocks accidental entry submission",
    );
    await page.evaluate(() => (window.__qa.failure = "create_task"));
    await page.getByRole("button", { name: "Save task", exact: true }).click();
    await page
      .getByRole("alert")
      .filter({ hasText: "Synthetic database failure" })
      .waitFor();
    await page.evaluate(() => (window.__qa.failure = ""));
    await page.getByLabel("Task name", { exact: true }).press("Enter");
    await page.waitForFunction(
      () =>
        document.querySelector(".capture-task select")?.selectedOptions[0]
          ?.textContent === "New task",
    );
    assert.equal(
      await page.evaluate(
        () =>
          window.__qa.calls.filter((c) => c.command === "create_time_entry")
            .length,
      ),
      0,
      "quick-add Enter must not create a time entry",
    );
    if (phone) {
      await page
        .getByRole("button", { name: "Hide notes", exact: true })
        .click();
      await page.getByRole("button", { name: /Day.s entries/ }).click();
      await page.locator(".time-entry").waitFor({ state: "visible" });
      await page
        .getByRole("button", { name: "Back to time entry", exact: true })
        .click();
      assert.equal(
        await page.getByLabel("Hours", { exact: true }).inputValue(),
        "1.25",
      );
      await page.getByRole("button", { name: /Day.s entries/ }).click();
      await page
        .getByRole("button", {
          name: "Edit Website redesign entry",
          exact: true,
        })
        .click();
      await page
        .getByRole("button", { name: "Save changes", exact: true })
        .waitFor({ state: "visible" });
      assert.equal(
        await page.getByLabel("Notes", { exact: true }).inputValue(),
        "Layout implementation",
      );
      await page.getByRole("button", { name: "Cancel", exact: true }).click();
      await page.getByLabel("Entry date", { exact: true }).fill("2026-07-15");
      await page
        .getByRole("button", { name: "Previous day", exact: true })
        .click();
      assert.equal(
        await page.getByLabel("Entry date", { exact: true }).inputValue(),
        "2026-07-14",
      );
      await page.getByRole("button", { name: "Today", exact: true }).click();
      assert.equal(
        await page.getByLabel("Entry date", { exact: true }).inputValue(),
        "2026-12-04",
      );
    }
    await page.evaluate(() => document.fonts.ready);
    await page.screenshot({
      path: resolve(output, `${name}-capture.png`),
      fullPage: true,
    });
    if (phone) {
      await page.getByRole("button", { name: /Day.s entries/ }).click();
      await page.screenshot({
        path: resolve(output, `${name}-entries.png`),
        fullPage: true,
      });
      await page
        .getByRole("button", { name: "Back to time entry", exact: true })
        .click();
      await page.getByLabel("Project", { exact: true }).selectOption("p1");
      await page
        .getByRole("button", { name: "Start timer", exact: true })
        .click();
      await page.getByRole("button", { name: "Pause", exact: true }).waitFor();
      await page.screenshot({
        path: resolve(output, `${name}-running.png`),
        fullPage: true,
      });
      const action = await page
        .getByRole("button", { name: "Add entry", exact: true })
        .boundingBox();
      const bottom = await page.locator(".sidebar").boundingBox();
      assert.ok(
        action.y + action.height <= bottom.y,
        `${name}: running timer leaves capture action visible`,
      );
      assert.ok(
        await page.evaluate(
          () => document.documentElement.scrollHeight <= innerHeight + 1,
        ),
        `${name}: running timer capture fits without scrolling`,
      );
    }
    assert.ok(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
      `${name}: no horizontal overflow`,
    );
    console.log(
      `${name}: quick creation, retry, draft preservation and responsive capture passed`,
    );
    await context.close();
  }
  const context = await browser.newContext({
    viewport: { width: 390, height: 844 },
    isMobile: true,
    hasTouch: true,
  });
  await context.addInitScript(fixture);
  const page = await context.newPage();
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto(origin + "/timer");
  await page
    .getByRole("button", { name: "Add project", exact: true })
    .waitFor();
  assert.equal(
    await page
      .getByRole("button", { name: "Add task", exact: true })
      .isDisabled(),
    true,
  );
  await page.evaluate(() => {
    window.__qa.db.clients = [];
  });
  await page.getByRole("button", { name: "Add project", exact: true }).click();
  await page.getByText("Projects need a client.", { exact: false }).waitFor();
  await page
    .getByLabel("Project name", { exact: true })
    .fill("Cannot save without a client");
  assert.equal(
    await page
      .getByRole("button", { name: "Save project", exact: true })
      .isDisabled(),
    true,
  );
  await page.getByLabel("Project name", { exact: true }).press("Escape");
  assert.equal(
    await page
      .getByRole("button", { name: "Add project", exact: true })
      .evaluate((button) => document.activeElement === button),
    true,
  );
  await page.getByLabel("Project", { exact: true }).selectOption("p1");
  await page.getByLabel("Hours", { exact: true }).fill("0.75");
  await page.getByRole("button", { name: "Add notes", exact: true }).click();
  await page
    .getByLabel("Notes", { exact: true })
    .fill("Keep notes when collapsed");
  await page.getByRole("button", { name: "Hide notes", exact: true }).click();
  await page.getByRole("button", { name: "Add entry", exact: true }).click();
  await page.getByText("Time entry saved.", { exact: true }).waitFor();
  assert.equal(
    await page.evaluate(() => window.__qa.db.entries.at(-1).notes),
    "Keep notes when collapsed",
  );
  await page.getByRole("button", { name: /Day.s entries/ }).click();
  await page.getByText("Keep notes when collapsed", { exact: true }).waitFor();
  await page
    .getByRole("button", { name: "Back to time entry", exact: true })
    .click();
  await page.getByLabel("Project", { exact: true }).selectOption("p1");
  await page.getByLabel("Hours", { exact: true }).fill("2");
  await page.getByRole("button", { name: "Add task", exact: true }).click();
  await page.getByLabel("Task name", { exact: true }).fill("Cancel this task");
  await page
    .getByRole("region", { name: "New task", exact: true })
    .getByRole("button", { name: "Cancel", exact: true })
    .click();
  assert.equal(
    await page.getByLabel("Hours", { exact: true }).inputValue(),
    "2",
  );
  assert.equal(
    await page.evaluate(() =>
      window.__qa.calls.some((c) => c.command === "create_task"),
    ),
    false,
  );
  await page.setViewportSize({ width: 320, height: 480 });
  await page
    .getByRole("button", { name: "Add entry", exact: true })
    .scrollIntoViewIfNeeded();
  assert.ok(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= innerWidth,
    ),
    "small viewport can scroll without horizontal clipping",
  );
  await context.close();
  console.log(
    "No-client setup, keyboard cancellation, collapsed-note save and short viewport checks passed",
  );
  assert.deepEqual(errors, []);
} finally {
  await browser.close();
}
