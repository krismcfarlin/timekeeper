import { useRef, useState } from "react";
import { Link } from "react-router-dom";
import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { client } from "../lib/client";
import { localDate, startOfPeriod } from "../lib/dates";
import { useActiveTimer } from "../lib/timer-context";
import { QuickCreate } from "../components/QuickCreate";
import {
  Button,
  Empty,
  ErrorMessage,
  Field,
  PageHeader,
  QueryState,
} from "../components/ui";

const blank = { project: "", task: "", hours: "", notes: "" };
const days = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
function addDays(date, count) {
  const d = new Date(`${date}T12:00:00`);
  d.setDate(d.getDate() + count);
  return localDate(d);
}
function formatHours(hours) {
  const minutes = Math.round((hours || 0) * 60);
  return `${Math.floor(minutes / 60)}h${minutes % 60 ? ` ${minutes % 60}m` : ""}`;
}

export default function Timer() {
  const qc = useQueryClient(),
    active = useActiveTimer();
  const [date, setDate] = useState(localDate()),
    [form, setForm] = useState(blank);
  const [editing, setEditing] = useState(null),
    [notice, setNotice] = useState("");
  const [quickAdd, setQuickAdd] = useState(null);
  const [entriesOpen, setEntriesOpen] = useState(false);
  const [notesOpen, setNotesOpen] = useState(false);
  const captureHeading = useRef(null);
  const entriesHeading = useRef(null);
  const quickTrigger = useRef(null);
  const start = localDate(startOfPeriod("week", new Date(`${date}T12:00:00`)));
  const week = Array.from({ length: 7 }, (_, i) => addDays(start, i));
  const projects = useQuery({
    queryKey: ["projects", "including-inactive"],
    queryFn: () => client.listProjects({ includeInactive: true }),
  });
  const tasks = useQuery({
    queryKey: ["tasks", form.project],
    queryFn: () => client.listTasks(form.project),
    enabled: Boolean(form.project),
  });
  const entries = useQuery({
    queryKey: ["week_entries", start, week[6]],
    queryFn: () =>
      client.listTimeEntries({ start, end: week[6], minHours: 0.001 }),
  });
  const rows = (entries.data || []).filter(
    (e) => e.date === date && e.id !== active.timer?.entryId,
  );
  const totalFor = (day) =>
    (entries.data || [])
      .filter((e) => e.date === day && e.id !== active.timer?.entryId)
      .reduce((sum, e) => sum + e.hours, 0);
  const weekTotal = week.reduce((sum, day) => sum + totalFor(day), 0);
  const save = useMutation({
    mutationFn: (data) =>
      editing
        ? client.updateTimeEntry(editing, data)
        : client.createTimeEntry(data),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["week_entries"] });
      qc.invalidateQueries({ queryKey: ["report_entries"] });
      setForm(blank);
      setEditing(null);
      setNotice("Time entry saved.");
    },
  });
  const remove = useMutation({
    mutationFn: (id) => client.deleteTimeEntry(id),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["week_entries"] });
      qc.invalidateQueries({ queryKey: ["report_entries"] });
      setNotice("Entry deleted.");
    },
  });
  function update(key, value) {
    setForm((f) => ({ ...f, [key]: value }));
    save.reset();
    setNotice("");
  }
  function submit(event) {
    event.preventDefault();
    if (quickAdd || save.isPending || active.busy === "starting") return;
    save.mutate({
      project: form.project,
      task: form.task || null,
      date,
      hours: Number(form.hours),
      notes: form.notes,
      ...(editing ? {} : { started_at: "", ended_at: "manual" }),
    });
  }
  async function startTimer() {
    if (await active.start(form.project, form.task, form.notes)) {
      setForm(blank);
      setNotice("");
      setNotesOpen(false);
    }
  }
  function changeDate(next) {
    if (!next || save.isPending || quickAdd || active.busy === "starting")
      return;
    if (editing && !window.confirm("Discard the unsaved entry changes?"))
      return;
    setDate(next);
    setEditing(null);
    setForm(blank);
    save.reset();
    setNotice("");
    setNotesOpen(false);
  }
  function closeQuickAdd() {
    setQuickAdd(null);
    requestAnimationFrame(() => quickTrigger.current?.focus());
  }
  function openQuickAdd(kind, event) {
    quickTrigger.current = event.currentTarget;
    setQuickAdd(kind);
  }
  function showEntries(open) {
    setEntriesOpen(open);
    requestAnimationFrame(() =>
      (open ? entriesHeading : captureHeading).current?.focus(),
    );
  }
  const selectedProject = (projects.data || []).find(
    (p) => p.id === form.project,
  );
  return (
    <div className={`timer-page${entriesOpen ? " entries-open" : ""}`}>
      <div className="desktop-time-heading">
        <PageHeader
          title="Your time, well spent."
          subtitle="A clear view of your working week."
        >
          <Button
            icon="prev"
            aria-label="Previous day"
            onClick={() => changeDate(addDays(date, -1))}
          />
          <Button variant="quiet" onClick={() => changeDate(localDate())}>
            Today
          </Button>
          <Button
            icon="next"
            aria-label="Next day"
            onClick={() => changeDate(addDays(date, 1))}
          />
        </PageHeader>
      </div>
      <div className="mobile-date-toolbar">
        <h1 className="sr-only">Your time</h1>
        <Button
          icon="prev"
          aria-label="Previous day"
          disabled={save.isPending || Boolean(quickAdd)}
          onClick={() => changeDate(addDays(date, -1))}
        />
        <input
          aria-label="Entry date"
          type="date"
          value={date}
          disabled={save.isPending || Boolean(quickAdd)}
          onChange={(event) => changeDate(event.target.value)}
        />
        <Button
          icon="next"
          aria-label="Next day"
          disabled={save.isPending || Boolean(quickAdd)}
          onClick={() => changeDate(addDays(date, 1))}
        />
        <Button
          variant="quiet"
          disabled={save.isPending || Boolean(quickAdd)}
          onClick={() => changeDate(localDate())}
        >
          Today
        </Button>
      </div>
      <div className="week-strip" role="group" aria-label="Choose day">
        {week.map((day, i) => (
          <button
            className={`day ${date === day ? "selected" : ""}`}
            key={day}
            aria-pressed={date === day}
            aria-label={`${days[i]} ${day}, ${formatHours(totalFor(day))}`}
            onClick={() => changeDate(day)}
          >
            <span>{days[i]}</span>
            <strong>{new Date(`${day}T12:00:00`).getDate()}</strong>
            <span className="day-meter">
              <span
                style={{
                  width: `${Math.min((totalFor(day) / 8) * 100, 100)}%`,
                }}
              />
            </span>
            <span>{formatHours(totalFor(day))}</span>
          </button>
        ))}
      </div>
      <div className="time-workspace">
        <section className="surface capture-surface">
          <div className="section-heading">
            <div>
              <h2>
                {new Date(`${date}T12:00:00`).toLocaleDateString("en-US", {
                  weekday: "long",
                  month: "long",
                  day: "numeric",
                })}
              </h2>
              <p>{rows.length} entries recorded</p>
            </div>
            <strong>{formatHours(totalFor(date))}</strong>
          </div>
          <form className="capture-form" onSubmit={submit}>
            <fieldset
              className="form-fields"
              disabled={save.isPending || active.busy === "starting"}
            >
              <h3
                ref={captureHeading}
                tabIndex={-1}
                className="capture-heading"
              >
                {editing ? "Edit time entry" : "What have you been working on?"}
              </h3>
              <ErrorMessage error={save.error} />
              <ErrorMessage
                error={projects.error}
                retry={() => projects.refetch()}
              />
              <ErrorMessage error={tasks.error} retry={() => tasks.refetch()} />
              <div className="form-grid">
                <div className="capture-choice capture-project">
                  <Field label="Project">
                    <select
                      value={form.project}
                      required
                      disabled={Boolean(quickAdd)}
                      onChange={(e) => {
                        update("project", e.target.value);
                        setForm((f) => ({ ...f, task: "" }));
                      }}
                    >
                      <option value="">Choose a project</option>
                      {(projects.data || [])
                        .filter((p) => p.active || p.id === form.project)
                        .map((p) => (
                          <option key={p.id} value={p.id}>
                            {p.name} · {p.client_name}
                          </option>
                        ))}
                    </select>
                  </Field>
                  <Button
                    icon="plus"
                    aria-label="Add project"
                    title="Add project"
                    aria-expanded={quickAdd === "project"}
                    disabled={Boolean(quickAdd)}
                    onClick={(event) => openQuickAdd("project", event)}
                  />
                </div>
                <div className="capture-choice capture-task">
                  <Field label="Task">
                    <select
                      value={form.task}
                      disabled={
                        !form.project || tasks.isPending || Boolean(quickAdd)
                      }
                      onChange={(e) => update("task", e.target.value)}
                    >
                      <option value="">No task</option>
                      {(tasks.data || []).map((t) => (
                        <option key={t.id} value={t.id}>
                          {t.name}
                        </option>
                      ))}
                    </select>
                  </Field>
                  <Button
                    icon="plus"
                    aria-label="Add task"
                    title="Add task"
                    aria-expanded={quickAdd === "task"}
                    disabled={!selectedProject?.active || Boolean(quickAdd)}
                    onClick={(event) => openQuickAdd("task", event)}
                  />
                </div>
                {quickAdd && (
                  <div className="span-2">
                    <QuickCreate
                      kind={quickAdd}
                      project={selectedProject}
                      onClose={closeQuickAdd}
                      onCreated={(id) => {
                        setForm((previous) =>
                          quickAdd === "project"
                            ? { ...previous, project: id, task: "" }
                            : { ...previous, task: id },
                        );
                        setNotice(
                          quickAdd === "project"
                            ? "Project added and selected."
                            : "Task added and selected.",
                        );
                        closeQuickAdd();
                      }}
                    />
                  </div>
                )}
                <div
                  className={`capture-notes span-2${notesOpen ? " notes-open" : ""}`}
                >
                  <Button
                    className="notes-toggle"
                    variant="quiet"
                    aria-expanded={notesOpen}
                    aria-controls="capture-notes-field"
                    onClick={() => setNotesOpen(!notesOpen)}
                  >
                    {notesOpen
                      ? "Hide notes"
                      : form.notes
                        ? "Edit notes"
                        : "Add notes"}
                  </Button>
                  <div id="capture-notes-field" className="notes-field">
                    <Field label="Notes">
                      <input
                        value={form.notes}
                        onChange={(e) => update("notes", e.target.value)}
                        placeholder="A short note for your future self"
                      />
                    </Field>
                  </div>
                </div>
              </div>
              <div className="capture-footer">
                <Field label="Hours">
                  <input
                    type="number"
                    min="0.001"
                    max="24"
                    step="any"
                    required
                    value={form.hours}
                    onChange={(e) => update("hours", e.target.value)}
                    placeholder="e.g. 1.5"
                  />
                </Field>
                <div className="actions">
                  {editing ? (
                    <Button
                      variant="quiet"
                      disabled={Boolean(quickAdd)}
                      onClick={() => {
                        setEditing(null);
                        setForm(blank);
                        setNotesOpen(false);
                        save.reset();
                      }}
                    >
                      Cancel
                    </Button>
                  ) : (
                    <Button
                      icon="play"
                      variant="quiet"
                      disabled={
                        !form.project ||
                        !selectedProject?.active ||
                        Boolean(active.timer) ||
                        Boolean(active.busy) ||
                        Boolean(quickAdd)
                      }
                      onClick={startTimer}
                    >
                      {active.busy === "starting"
                        ? "Starting..."
                        : "Start timer"}
                    </Button>
                  )}
                  <Button
                    type="submit"
                    variant="primary"
                    disabled={save.isPending || Boolean(quickAdd)}
                  >
                    {save.isPending
                      ? "Saving..."
                      : editing
                        ? "Save changes"
                        : "Add entry"}
                  </Button>
                </div>
              </div>
              {notice && (
                <p className="notice" role="status">
                  {notice}
                </p>
              )}
            </fieldset>
          </form>
          <div className="mobile-entry-switch">
            <Button
              disabled={save.isPending || Boolean(quickAdd)}
              onClick={() => showEntries(!entriesOpen)}
            >
              {entriesOpen
                ? "Back to time entry"
                : entries.isError
                  ? "Review entry loading error"
                  : entries.isPending
                    ? "Loading entries..."
                    : `Day's entries · ${rows.length}`}
              <span>
                {!entriesOpen && !entries.isError
                  ? formatHours(totalFor(date))
                  : ""}
              </span>
            </Button>
          </div>
          <div className="timer-ledger">
            <h2
              className="mobile-ledger-heading"
              ref={entriesHeading}
              tabIndex={-1}
            >
              Recorded time
            </h2>
            <ErrorMessage error={remove.error} />
            <QueryState query={entries}>
              {rows.length ? (
                rows.map((entry) => (
                  <article key={entry.id} className="time-entry">
                    <span className="project-initial">
                      {(entry.client_name || entry.project_name || "P").slice(
                        0,
                        1,
                      )}
                    </span>
                    <div className="entry-content">
                      <h3>{entry.project_name}</h3>
                      {entry.notes && <p>{entry.notes}</p>}
                      <small>
                        {entry.client_name}
                        {entry.task_name ? ` · ${entry.task_name}` : ""}
                        {entry.invoice_id ? " · Invoiced" : ""}
                      </small>
                    </div>
                    <strong className="duration">
                      {formatHours(entry.hours)}
                    </strong>
                    <div className="entry-actions">
                      <Button
                        icon="play"
                        aria-label={`Start timer for ${entry.project_name}`}
                        disabled={
                          Boolean(active.timer) ||
                          Boolean(active.busy) ||
                          !entry.project_active
                        }
                        onClick={() =>
                          active.start(
                            entry.project_id,
                            entry.task_id || "",
                            entry.notes,
                          )
                        }
                      >
                        Start
                      </Button>
                      <Button
                        icon="edit"
                        aria-label={`Edit ${entry.project_name} entry`}
                        disabled={
                          save.isPending ||
                          Boolean(entry.invoice_id) ||
                          Boolean(quickAdd)
                        }
                        onClick={() => {
                          setEditing(entry.id);
                          setForm({
                            project: entry.project_id,
                            task: entry.task_id || "",
                            hours: String(entry.hours),
                            notes: entry.notes || "",
                          });
                          save.reset();
                          setNotesOpen(Boolean(entry.notes));
                          showEntries(false);
                          requestAnimationFrame(() =>
                            document
                              .querySelector(".capture-form")
                              .scrollIntoView({
                                block: "nearest",
                                behavior: "instant",
                              }),
                          );
                        }}
                      />
                      <Button
                        icon="trash"
                        variant="danger quiet"
                        aria-label={`Delete ${entry.project_name} entry`}
                        disabled={remove.isPending || Boolean(entry.invoice_id)}
                        onClick={() => {
                          if (
                            window.confirm(
                              "Delete this time entry? This cannot be undone.",
                            )
                          )
                            remove.mutate(entry.id);
                        }}
                      />
                    </div>
                  </article>
                ))
              ) : (
                <Empty title="A fresh page for your day.">
                  Add time above or start a timer when work begins.
                </Empty>
              )}
            </QueryState>
            <div className="entry-total">
              <span>Total for the day</span>
              <strong>{formatHours(totalFor(date))}</strong>
            </div>
          </div>
        </section>
        <aside className="week-summary">
          <h2>This week</h2>
          <dl>
            <div>
              <dt>Tracked time</dt>
              <dd>{formatHours(weekTotal)}</dd>
            </div>
            <div>
              <dt>Not yet invoiced</dt>
              <dd>
                {formatHours(
                  (entries.data || [])
                    .filter(
                      (e) => !e.invoice_id && e.id !== active.timer?.entryId,
                    )
                    .reduce((sum, e) => sum + e.hours, 0),
                )}
              </dd>
            </div>
          </dl>
          <p>
            Keep your hours here. Turn them into an invoice when you're ready.
          </p>
          <Link to="/invoices/new">Create an invoice</Link>
        </aside>
      </div>
    </div>
  );
}
