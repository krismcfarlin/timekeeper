import { useState } from "react";
import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { client } from "../lib/client";
import {
  Button,
  Empty,
  ErrorMessage,
  Field,
  PageHeader,
  QueryState,
  Segments,
} from "../components/ui";

function ProjectRow({ project, tasks, edit, toggle, busy, refresh }) {
  const [name, setName] = useState("");
  const add = useMutation({
    mutationFn: () =>
      client.createTask({ project: project.id, name: name.trim() }),
    onSuccess: () => {
      refresh();
      setName("");
    },
  });
  const remove = useMutation({
    mutationFn: (id) => client.deleteTask(id),
    onSuccess: refresh,
  });
  return (
    <article>
      <div className="record-row">
        <div className="record-info">
          <span className="record-initial">{project.name.slice(0, 1)}</span>
          <div>
            <h2>{project.name}</h2>
            <p>
              {project.client_name} · {tasks.length} tasks
            </p>
          </div>
        </div>
        <div className="actions">
          <Button icon="edit" onClick={() => edit(project)}>
            Edit
          </Button>
          <Button
            variant="quiet"
            onClick={() => toggle(project)}
            disabled={busy}
          >
            {project.active ? "Archive" : "Restore"}
          </Button>
        </div>
      </div>
      <div className="project-tasks">
        <ErrorMessage error={add.error || remove.error} />
        {tasks.map((task) => (
          <div className="task-row" key={task.id}>
            <span>{task.name}</span>
            <Button
              icon="trash"
              variant="quiet danger"
              aria-label={`Delete task ${task.name}`}
              disabled={remove.isPending}
              onClick={() => {
                if (window.confirm(`Delete task "${task.name}"?`))
                  remove.mutate(task.id);
              }}
            />
          </div>
        ))}
        {project.active && (
          <form
            className="task-form"
            onSubmit={(e) => {
              e.preventDefault();
              if (name.trim()) add.mutate();
            }}
          >
            <Field label={`New task for ${project.name}`}>
              <input
                value={name}
                onChange={(e) => setName(e.target.value)}
                required
                maxLength={200}
                placeholder="Add a task"
              />
            </Field>
            <Button
              type="submit"
              icon="plus"
              disabled={add.isPending || !name.trim()}
            >
              {add.isPending ? "Adding..." : "Add task"}
            </Button>
          </form>
        )}
      </div>
    </article>
  );
}

export default function Projects() {
  const qc = useQueryClient();
  const [tab, setTab] = useState("Active"),
    [search, setSearch] = useState("");
  const [form, setForm] = useState(null),
    [editing, setEditing] = useState(null),
    [notice, setNotice] = useState("");
  const projects = useQuery({
    queryKey: ["projects", "including-inactive"],
    queryFn: () => client.listProjects({ includeInactive: true }),
  });
  const clients = useQuery({
    queryKey: ["clients", "including-archived"],
    queryFn: () => client.listClients({ includeArchived: true }),
  });
  const tasks = useQuery({
    queryKey: ["all_tasks"],
    queryFn: () => client.listTasks(),
  });
  const save = useMutation({
    mutationFn: (data) =>
      editing
        ? client.updateProject(editing, data)
        : client.createProject(data),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["projects"] });
      setForm(null);
      setNotice("Project saved.");
    },
  });
  const toggle = useMutation({
    mutationFn: (p) => client.setProjectActive(p.id, !p.active),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["projects"] });
      setNotice("Project status updated.");
    },
  });
  const rows = (projects.data || []).filter(
    (p) =>
      Boolean(p.active) === (tab === "Active") &&
      `${p.name} ${p.client_name}`.toLowerCase().includes(search.toLowerCase()),
  );
  function edit(p) {
    setEditing(p.id);
    setForm({ name: p.name, client: p.client_id, active: p.active });
    save.reset();
  }
  return (
    <>
      <PageHeader
        title="Projects"
        subtitle="Give every hour a place to belong."
      >
        <Button
          icon="plus"
          variant="primary"
          onClick={() => {
            setEditing(null);
            setForm({ name: "", client: "", active: true });
            save.reset();
          }}
        >
          New project
        </Button>
      </PageHeader>
      <div className="list-filters">
        <input
          className="search"
          aria-label="Search projects"
          placeholder="Search projects or clients"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />
        <Segments
          values={["Active", "Archived"]}
          value={tab}
          onChange={setTab}
          label="Project status"
        />
      </div>
      <ErrorMessage error={toggle.error || tasks.error || clients.error} />
      {notice && (
        <p role="status" className="notice">
          {notice}
        </p>
      )}
      <section className="surface">
        {form && (
          <form
            className="inline-form"
            onSubmit={(e) => {
              e.preventDefault();
              save.mutate({ ...form, name: form.name.trim() });
            }}
          >
            <h2>{editing ? "Edit project" : "New project"}</h2>
            <ErrorMessage error={save.error} />
            <fieldset className="form-fields" disabled={save.isPending}>
              <div className="form-grid">
                <Field label="Project name">
                  <input
                    value={form.name}
                    onChange={(e) =>
                      setForm((f) => ({ ...f, name: e.target.value }))
                    }
                    required
                    maxLength={200}
                  />
                </Field>
                <Field label="Client">
                  <select
                    value={form.client}
                    onChange={(e) =>
                      setForm((f) => ({ ...f, client: e.target.value }))
                    }
                    required
                  >
                    <option value="">Choose a client</option>
                    {(clients.data || [])
                      .filter((c) => !c.archived || c.id === form.client)
                      .map((c) => (
                        <option key={c.id} value={c.id}>
                          {c.name}
                        </option>
                      ))}
                  </select>
                </Field>
              </div>
              <div className="form-actions">
                <Button disabled={save.isPending} onClick={() => setForm(null)}>
                  Cancel
                </Button>
                <Button
                  variant="primary"
                  type="submit"
                  disabled={save.isPending || !form.name.trim()}
                >
                  {save.isPending ? "Saving..." : "Save project"}
                </Button>
              </div>
            </fieldset>
          </form>
        )}
        <QueryState query={projects}>
          {rows.length ? (
            rows.map((p) => (
              <ProjectRow
                key={p.id}
                project={p}
                tasks={(tasks.data || []).filter((t) => t.project === p.id)}
                edit={edit}
                toggle={(p) => toggle.mutate(p)}
                busy={toggle.isPending}
                refresh={() => {
                  qc.invalidateQueries({ queryKey: ["all_tasks"] });
                  qc.invalidateQueries({ queryKey: ["tasks"] });
                }}
              />
            ))
          ) : (
            <Empty title="No projects here.">
              Add a project or choose a different filter.
            </Empty>
          )}
        </QueryState>
      </section>
    </>
  );
}
