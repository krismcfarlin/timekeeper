import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useSearchParams } from "react-router-dom";
import { client } from "../lib/client";
import { localDate, startOfPeriod, shiftPeriod } from "../lib/dates";
import {
  Button,
  Empty,
  PageHeader,
  QueryState,
  Segments,
} from "../components/ui";

function csvCell(value) {
  const text = String(value ?? "");
  return `"${(/^[=+@\-\t\r]/.test(text) ? "'" + text : text).replaceAll('"', '""')}"`;
}
function downloadCsv(entries, filename) {
  const rows = [
    ["Date", "Client", "Project", "Task", "Notes", "Hours"],
    ...entries.map((e) => [
      e.date,
      e.client_name,
      e.project_name,
      e.task_name,
      e.notes,
      e.hours.toFixed(4),
    ]),
  ];
  const url = URL.createObjectURL(
    new Blob([rows.map((row) => row.map(csvCell).join(",")).join("\r\n")], {
      type: "text/csv;charset=utf-8",
    }),
  );
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
export default function Reports() {
  const [params, setParams] = useSearchParams();
  const period = ["week", "month", "year"].includes(params.get("period"))
    ? params.get("period")
    : "week";
  const refString = params.get("date"),
    parsed =
      refString && /^\d{4}-\d{2}-\d{2}$/.test(refString)
        ? new Date(`${refString}T12:00:00`)
        : new Date();
  const reference = Number.isFinite(parsed.getTime()) ? parsed : new Date();
  const filter = params.get("clientId") || "";
  const [expanded, setExpanded] = useState(null);
  const first = startOfPeriod(period, reference),
    next = shiftPeriod(period, first, 1),
    last = new Date(next);
  last.setDate(last.getDate() - 1);
  const start = localDate(first),
    end = localDate(last);
  const query = useQuery({
    queryKey: ["report_entries", start, end],
    queryFn: () => client.listTimeEntries({ start, end, minHours: 0.001 }),
  });
  const all = query.data || [],
    rows = all.filter((e) => !filter || e.client_id === filter);
  const groups = new Map();
  for (const entry of rows) {
    if (!groups.has(entry.client_id))
      groups.set(entry.client_id, {
        name: entry.client_name || "Unknown client",
        entries: [],
        hours: 0,
        projects: new Set(),
      });
    const group = groups.get(entry.client_id);
    group.entries.push(entry);
    group.hours += entry.hours;
    group.projects.add(entry.project_name);
  }
  const total = rows.reduce((sum, e) => sum + e.hours, 0);
  const label =
    period === "week"
      ? `${first.toLocaleDateString("en-US", { month: "short", day: "numeric" })} - ${last.toLocaleDateString("en-US", { month: "short", day: "numeric", year: "numeric" })}`
      : reference.toLocaleDateString(
          "en-US",
          period === "month"
            ? { month: "long", year: "numeric" }
            : { year: "numeric" },
        );
  function change(values) {
    const nextParams = new URLSearchParams(params);
    Object.entries(values).forEach(([key, value]) =>
      value ? nextParams.set(key, value) : nextParams.delete(key),
    );
    setParams(nextParams);
    setExpanded(null);
  }
  const buckets = Array.from(
    { length: period === "week" ? 7 : period === "year" ? 12 : last.getDate() },
    (_, i) => {
      const day = new Date(first);
      if (period === "year") day.setMonth(i);
      else day.setDate(day.getDate() + i);
      const date = localDate(day),
        values = rows.filter((e) =>
          period === "year"
            ? e.date.slice(0, 7) === date.slice(0, 7)
            : e.date === date,
        );
      return {
        label:
          period === "week"
            ? day.toLocaleDateString("en-US", { weekday: "short" })
            : period === "year"
              ? day.toLocaleDateString("en-US", { month: "short" })
              : String(day.getDate()),
        hours: values.reduce((sum, e) => sum + e.hours, 0),
      };
    },
  );
  const max = Math.max(...buckets.map((b) => b.hours), 1);
  return (
    <>
      <PageHeader title="Reports" subtitle="See where your time goes.">
        <Button
          icon="download"
          disabled={!rows.length || query.isError}
          onClick={() => downloadCsv(rows, `timekeeper-${period}-${start}.csv`)}
        >
          Export CSV
        </Button>
      </PageHeader>
      <div className="report-toolbar">
        <div className="report-navigation">
          <Button
            icon="prev"
            aria-label="Previous period"
            onClick={() =>
              change({ date: localDate(shiftPeriod(period, reference, -1)) })
            }
          />
          <strong>{label}</strong>
          <Button
            icon="next"
            aria-label="Next period"
            onClick={() =>
              change({ date: localDate(shiftPeriod(period, reference, 1)) })
            }
          />
        </div>
        <Segments
          values={["week", "month", "year"]}
          value={period}
          onChange={(value) => change({ period: value })}
          label="Report period"
        />
        {filter && (
          <Button onClick={() => change({ clientId: "" })}>
            Clear filter:{" "}
            {all.find((e) => e.client_id === filter)?.client_name || "client"}
          </Button>
        )}
      </div>
      <section className="surface">
        <QueryState query={query}>
          <div className="report-total">
            <div>
              <strong>{total.toFixed(2)}h</strong>
              <p>Total tracked (decimal hours) · {rows.length} entries</p>
            </div>
          </div>
          {rows.length ? (
            <div
              className={`report-chart ${period === "month" ? "many-bars" : ""}`}
              role="img"
              aria-label={`${label}. ${buckets.map((b) => `${b.label}: ${b.hours.toFixed(2)} hours`).join("; ")}`}
            >
              {buckets.map((b, i) => (
                <div key={i} title={`${b.label}: ${b.hours.toFixed(2)} hours`}>
                  <span>{period === "week" ? b.hours.toFixed(1) : ""}</span>
                  <div
                    className="bar"
                    style={{ height: `${(b.hours / max) * 120}px` }}
                  />
                  <span>
                    {period !== "month" ||
                    i % 5 === 0 ||
                    i === buckets.length - 1
                      ? b.label
                      : ""}
                  </span>
                </div>
              ))}
            </div>
          ) : (
            <Empty title="No time in this period.">
              Choose another period or clear the client filter.
            </Empty>
          )}
          <div className="section-heading">
            <h2>Time by client</h2>
            <span className="hint">{label}</span>
          </div>
          {Array.from(groups.entries())
            .sort((a, b) => b[1].hours - a[1].hours)
            .map(([id, group]) => (
              <div key={id}>
                <button
                  className="report-client"
                  aria-expanded={expanded === id}
                  aria-controls={`client-detail-${id}`}
                  onClick={() => setExpanded(expanded === id ? null : id)}
                >
                  <div>
                    <h3>{group.name}</h3>
                    <span>{Array.from(group.projects).join(", ")}</span>
                  </div>
                  <strong>{group.hours.toFixed(2)}h</strong>
                </button>
                {expanded === id && (
                  <div id={`client-detail-${id}`}>
                    <div className="section-heading">
                      <span className="hint">
                        {group.entries.length} entries
                      </span>
                      <Button
                        icon="download"
                        onClick={() =>
                          downloadCsv(group.entries, `client-time-${start}.csv`)
                        }
                      >
                        Export client CSV
                      </Button>
                    </div>
                    <div
                      className="table-scroll"
                      role="region"
                      aria-label={`${group.name} time entries`}
                      tabIndex={0}
                    >
                      <table className="detail-table">
                        <thead>
                          <tr>
                            <th>Date</th>
                            <th>Project</th>
                            <th>Task</th>
                            <th>Notes</th>
                            <th>Hours</th>
                          </tr>
                        </thead>
                        <tbody>
                          {group.entries.map((e) => (
                            <tr key={e.id}>
                              <td>{e.date}</td>
                              <td>{e.project_name}</td>
                              <td>{e.task_name || "-"}</td>
                              <td>{e.notes || "-"}</td>
                              <td>{e.hours.toFixed(2)}</td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  </div>
                )}
              </div>
            ))}
        </QueryState>
      </section>
    </>
  );
}
