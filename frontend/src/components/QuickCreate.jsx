import { useEffect, useRef, useState } from "react";
import { Link } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { client } from "../lib/client";
import { Button, ErrorMessage, Field } from "./ui";

export function QuickCreate({ kind, project, onCreated, onClose }) {
  const qc = useQueryClient();
  const nameInput = useRef(null);
  const clientInput = useRef(null);
  const [name, setName] = useState("");
  const [clientId, setClientId] = useState(project?.client_id || "");
  const isProject = kind === "project";
  const clients = useQuery({
    queryKey: ["clients", "active"],
    queryFn: () => client.listClients(),
    enabled: isProject,
  });
  const activeClients = (clients.data || []).filter((c) => !c.archived);
  const save = useMutation({
    mutationFn: () =>
      isProject
        ? client.createProject({
            name: name.trim(),
            client: clientId,
            active: true,
          })
        : client.createTask({ name: name.trim(), project: project.id }),
    onSuccess: async (id) => {
      await qc.invalidateQueries({
        queryKey: [isProject ? "projects" : "tasks"],
      });
      if (!isProject) await qc.invalidateQueries({ queryKey: ["all_tasks"] });
      onCreated(id);
    },
  });
  useEffect(() => {
    nameInput.current?.focus();
  }, []);

  function submit() {
    if (save.isPending || !name.trim()) return;
    if (
      isProject &&
      (!clientInput.current?.reportValidity() ||
        !activeClients.some((c) => c.id === clientId))
    )
      return;
    save.mutate();
  }

  return (
    <section
      className="quick-create"
      aria-label={`New ${kind}`}
      onKeyDown={(event) => {
        if (
          event.key === "Enter" &&
          event.target.tagName !== "BUTTON" &&
          !event.nativeEvent.isComposing
        ) {
          event.preventDefault();
          submit();
        }
        if (event.key === "Escape" && !save.isPending) {
          event.preventDefault();
          onClose();
        }
      }}
    >
      <h3>{isProject ? "New project" : `New task for ${project.name}`}</h3>
      <ErrorMessage error={save.error} />
      {isProject && (
        <ErrorMessage error={clients.error} retry={() => clients.refetch()} />
      )}
      <fieldset className="form-fields" disabled={save.isPending}>
        <div className="form-grid">
          <Field
            label={isProject ? "Project name" : "Task name"}
            className={isProject ? "" : "span-2"}
          >
            <input
              ref={nameInput}
              value={name}
              maxLength={200}
              onChange={(event) => setName(event.target.value)}
            />
          </Field>
          {isProject && (
            <Field label="Client">
              <select
                ref={clientInput}
                value={clientId}
                required
                onChange={(event) => setClientId(event.target.value)}
                disabled={clients.isPending || Boolean(clients.error)}
              >
                <option value="">
                  {clients.isPending ? "Loading clients..." : "Choose a client"}
                </option>
                {activeClients.map((c) => (
                  <option value={c.id} key={c.id}>
                    {c.name}
                  </option>
                ))}
              </select>
            </Field>
          )}
        </div>
        {isProject && clients.isSuccess && !activeClients.length && (
          <p className="hint">
            Projects need a client.{" "}
            <Link to="/clients?new=1">Add a client on the Clients page</Link>.
          </p>
        )}
        <div className="form-actions">
          <Button onClick={onClose}>Cancel</Button>
          <Button
            variant="primary"
            onClick={submit}
            disabled={
              !name.trim() ||
              (isProject && !activeClients.some((c) => c.id === clientId))
            }
          >
            {save.isPending ? "Saving..." : `Save ${kind}`}
          </Button>
        </div>
      </fieldset>
    </section>
  );
}
