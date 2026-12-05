import { useState } from "react";
import { Link } from "react-router-dom";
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

const blank = { name: "", email: "", phone: "", notes: "" };
export default function Clients() {
  const qc = useQueryClient();
  const [tab, setTab] = useState("Active"),
    [search, setSearch] = useState("");
  const [form, setForm] = useState(null),
    [editing, setEditing] = useState(null);
  const [notice, setNotice] = useState("");
  const clients = useQuery({
    queryKey: ["clients", "including-archived"],
    queryFn: () => client.listClients({ includeArchived: true }),
  });
  const save = useMutation({
    mutationFn: (data) =>
      editing ? client.updateClient(editing, data) : client.createClient(data),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["clients"] });
      setForm(null);
      setNotice("Client saved.");
    },
  });
  const archive = useMutation({
    mutationFn: (c) => client.setClientArchived(c.id, !c.archived),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["clients"] });
      setNotice("Client status updated.");
    },
  });
  const rows = (clients.data || []).filter(
    (c) =>
      Boolean(c.archived) === (tab === "Archived") &&
      `${c.name} ${c.email}`.toLowerCase().includes(search.toLowerCase()),
  );
  function update(key, value) {
    setForm((f) => ({ ...f, [key]: value }));
    save.reset();
  }
  return (
    <>
      <PageHeader
        title="Clients"
        subtitle="The people and teams you work with."
      >
        <Button
          icon="plus"
          variant="primary"
          onClick={() => {
            setEditing(null);
            setForm(blank);
            save.reset();
          }}
        >
          New client
        </Button>
      </PageHeader>
      <div className="list-filters">
        <input
          aria-label="Search clients"
          className="search"
          placeholder="Search clients"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />
        <Segments
          values={["Active", "Archived"]}
          value={tab}
          onChange={setTab}
          label="Client status"
        />
      </div>
      <ErrorMessage error={archive.error} />
      {notice && (
        <p className="notice" role="status">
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
            <h2>{editing ? "Edit client" : "New client"}</h2>
            <ErrorMessage error={save.error} />
            <fieldset className="form-fields" disabled={save.isPending}>
              <div className="form-grid">
                <Field label="Client name">
                  <input
                    required
                    maxLength={200}
                    value={form.name}
                    onChange={(e) => update("name", e.target.value)}
                  />
                </Field>
                <Field label="Email">
                  <input
                    type="email"
                    value={form.email}
                    onChange={(e) => update("email", e.target.value)}
                  />
                </Field>
                <Field label="Phone (optional)">
                  <input
                    type="tel"
                    value={form.phone}
                    onChange={(e) => update("phone", e.target.value)}
                  />
                </Field>
                <Field label="Notes (optional)">
                  <textarea
                    rows={2}
                    value={form.notes}
                    onChange={(e) => update("notes", e.target.value)}
                  />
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
                  {save.isPending ? "Saving..." : "Save client"}
                </Button>
              </div>
            </fieldset>
          </form>
        )}
        <QueryState query={clients}>
          {rows.length ? (
            rows.map((c) => (
              <article className="record-row" key={c.id}>
                <div className="record-info">
                  <span className="record-initial">
                    {c.name.slice(0, 2).toUpperCase()}
                  </span>
                  <div>
                    <h2>{c.name}</h2>
                    {c.email && <p>{c.email}</p>}
                    {c.phone && <p>{c.phone}</p>}
                  </div>
                </div>
                <div className="actions">
                  <Link to={`/reports?clientId=${c.id}`}>View time</Link>
                  <Button
                    icon="edit"
                    onClick={() => {
                      setEditing(c.id);
                      setForm({
                        name: c.name,
                        email: c.email || "",
                        phone: c.phone || "",
                        notes: c.notes || "",
                      });
                      save.reset();
                    }}
                  >
                    Edit
                  </Button>
                  <Button
                    variant="quiet"
                    disabled={archive.isPending}
                    onClick={() => archive.mutate(c)}
                  >
                    {c.archived ? "Restore" : "Archive"}
                  </Button>
                </div>
              </article>
            ))
          ) : (
            <Empty
              title={
                search
                  ? "No clients found."
                  : tab === "Archived"
                    ? "No archived clients."
                    : "Your client list starts here."
              }
            >
              {search
                ? "Try a different name or email."
                : "Add a client to give your work a home."}
            </Empty>
          )}
        </QueryState>
      </section>
    </>
  );
}
