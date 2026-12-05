export function fixture() {
  const RealDate = Date;
  let milliseconds = new RealDate("2026-12-04T20:00:00Z").getTime();
  window.Date = class extends RealDate {
    constructor(...args) {
      super(...(args.length ? args : [milliseconds]));
    }
    static now() {
      return milliseconds;
    }
  };
  const db = {
    clients: [
      {
        id: "c1",
        name: "Northstar Demo",
        email: "hello@example.com",
        phone: "",
        notes: "",
        archived: false,
      },
      {
        id: "c2",
        name: "Archived Demo",
        email: "",
        phone: "",
        notes: "",
        archived: true,
      },
    ],
    projects: [
      {
        id: "p1",
        name: "Website redesign",
        client_id: "c1",
        client_name: "Northstar Demo",
        active: true,
      },
    ],
    tasks: [{ id: "t1", name: "Development", project: "p1" }],
    entries: [
      {
        id: "e1",
        project_id: "p1",
        task_id: "t1",
        date: "2026-12-04",
        hours: 2.5,
        notes: "Layout implementation",
        ended_at: "manual",
        started_at: "",
        project_name: "Website redesign",
        project_active: true,
        client_id: "c1",
        client_name: "Northstar Demo",
        task_name: "Development",
        invoice_id: null,
      },
    ],
    invoices: [
      {
        id: "i1",
        invoice_number: "101",
        client_id: "c1",
        client_name: "Northstar Demo",
        date_from: "2026-12-01",
        date_to: "2026-12-04",
        issue_date: "2026-12-04",
        due_date: "net_30",
        po_number: "",
        subject: "Design",
        notes: "",
        discount: 0,
        currency: "USD",
        status: "draft",
        total: 125,
      },
    ],
    items: [
      {
        id: "li1",
        description: "Manual expense",
        quantity: 1,
        unit_price: 125,
        item_type: "expense",
        source_entry_ids: [],
      },
    ],
  };
  const saved = sessionStorage.getItem("fixture-db");
  if (saved) Object.assign(db, JSON.parse(saved));
  let sequence = 0;
  const qa = (window.__qa = {
    db,
    failure: "",
    calls: [],
    print: "",
    loggedIn: location.pathname !== "/login",
    cloud: {
      configured: false,
      supported: true,
      connected: false,
      credential_error: null,
      email: null,
      linked: false,
      dirty: true,
      pending: false,
      local_revision: 2,
      cloud_version: 0,
      backups: [],
    },
    cloudOutcome: null,
    advance: (ms) => {
      milliseconds += ms;
    },
  });
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = {
    transformCallback: () => ++sequence,
    unregisterCallback() {},
    async invoke(command, args = {}) {
      qa.calls.push({ command, args });
      if (qa.failure === command) throw Error("Synthetic database failure");
      if (command === "auth_status")
        return { initialized: true, logged_in: qa.loggedIn };
      if (command === "cloud_command") {
        const request = args.request;
        let outcome = null,
          message = "";
        if (request.action === "sign_in") {
          qa.cloud.connected = true;
          qa.cloud.linked = true;
          qa.cloud.email = request.email;
          message =
            "Cloud account connected. Check for updates to start syncing.";
        }
        if (request.action === "sign_up")
          message = "Check your email for a confirmation code.";
        if (request.action === "confirm")
          message = "Email confirmed. You can now sign in.";
        if (request.action === "disconnect") {
          qa.cloud.connected = false;
          qa.cloud.email = null;
          message =
            "Disconnected. Local records and account ownership are unchanged.";
        }
        if (request.action === "sync") {
          outcome = qa.cloudOutcome || {
            kind: "current",
            local_revision: 2,
            cloud_version: 1,
            local_records: 4,
            cloud_records: 4,
          };
          if (request.choice) {
            outcome = {
              ...outcome,
              kind:
                request.choice.action === "use_cloud"
                  ? "downloaded"
                  : "uploaded",
            };
            qa.cloud.dirty = false;
            qa.cloud.cloud_version = 1;
            qa.cloud.backups = [
              { id: "fixture-backup", created: 1796414400, cloud_version: 0 },
            ];
          }
        }
        if (request.action === "restore") {
          qa.cloud.dirty = true;
          message =
            "Backup restored on this device. Check for updates before syncing it.";
        }
        return structuredClone({ status: qa.cloud, outcome, message });
      }
      if (
        command.startsWith("plugin:event|") ||
        command.startsWith("update_tray_")
      )
        return ++sequence;
      if (command === "login" || command === "setup_owner_password") {
        qa.loggedIn = true;
        return null;
      }
      if (command === "logout") {
        qa.loggedIn = false;
        return null;
      }
      if (command === "list_projects")
        return structuredClone(
          db.projects.filter((p) => p.active || args.includeInactive),
        );
      if (command === "list_clients")
        return structuredClone(
          db.clients.filter((c) => !c.archived || args.includeArchived),
        );
      if (command === "list_tasks")
        return structuredClone(
          db.tasks.filter(
            (t) => !args.projectId || t.project === args.projectId,
          ),
        );
      if (command === "list_time_entries")
        return structuredClone(
          db.entries.filter(
            (e) =>
              e.date >= args.startDate &&
              e.date <= args.endDate &&
              e.hours >= args.minHours,
          ),
        );
      if (command === "list_invoices") return structuredClone(db.invoices);
      if (command === "get_last_invoice_number") return "101";
      if (command === "get_invoice_detail")
        return structuredClone({
          invoice: db.invoices.find((i) => i.id === args.id),
          line_items: db.items,
        });
      if (command === "list_uninvoiced_time")
        return structuredClone(
          db.entries.filter(
            (e) =>
              e.client_id === args.clientId &&
              e.date >= args.dateFrom &&
              e.date <= args.dateTo &&
              !e.invoice_id,
          ),
        );
      if (command === "open_print_preview") {
        qa.print = args.html;
        return null;
      }
      if (command === "save_invoice") return args.input.id || "i1";
      if (command === "create_time_entry") {
        const id = "e" + (++sequence + 100);
        db.entries.push({
          ...args.input,
          id,
          project_name: "Website redesign",
          project_active: true,
          client_id: "c1",
          client_name: "Northstar Demo",
          task_name: "Development",
          invoice_id: null,
        });
        sessionStorage.setItem("fixture-db", JSON.stringify(db));
        return id;
      }
      if (command === "update_time_entry") {
        Object.assign(
          db.entries.find((e) => e.id === args.id),
          args.input,
        );
        sessionStorage.setItem("fixture-db", JSON.stringify(db));
        return args.id;
      }
      if (command === "delete_time_entry") {
        db.entries = db.entries.filter((e) => e.id !== args.id);
        return null;
      }
      if (command === "create_task") {
        const id = "t" + (++sequence + 100);
        db.tasks.push({
          id,
          name: args.input.name,
          project: args.input.project_id,
        });
        return id;
      }
      if (command === "create_project") {
        const id = "p" + (++sequence + 100);
        db.projects.push({
          id,
          name: args.input.name,
          client_id: args.input.client_id,
          client_name: db.clients.find((c) => c.id === args.input.client_id)
            ?.name,
          active: args.input.active,
        });
        return id;
      }
      if (command === "delete_task") {
        db.tasks = db.tasks.filter((t) => t.id !== args.id);
        return null;
      }
      if (command === "set_client_archived") {
        db.clients.find((c) => c.id === args.id).archived = args.archived;
        return null;
      }
      if (command === "set_project_active") {
        db.projects.find((p) => p.id === args.id).active = args.active;
        return null;
      }
      if (command === "update_invoice_status") {
        db.invoices.find((i) => i.id === args.id).status = args.status;
        return null;
      }
      if (command === "delete_invoice") {
        db.invoices = db.invoices.filter((i) => i.id !== args.id);
        return null;
      }
      throw Error("Fixture blocked unexpected command: " + command);
    },
  };
}
