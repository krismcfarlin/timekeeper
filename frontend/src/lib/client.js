import { invoke } from "@tauri-apps/api/core";

function command(name, args = {}) {
  return invoke(name, args);
}

function hasOwn(obj, key) {
  return Object.prototype.hasOwnProperty.call(obj, key);
}

export const client = {
  cloud(request = { action: "status" }) {
    return command("cloud_command", { request });
  },
  async authStatus() {
    const status = await command("auth_status");
    return {
      initialized: status.initialized,
      loggedIn: status.logged_in ?? false,
    };
  },

  login(password) {
    return command("login", { password });
  },

  setupOwnerPassword(password) {
    return command("setup_owner_password", { password });
  },

  logout() {
    return command("logout");
  },

  listClients({ includeArchived = false } = {}) {
    return command("list_clients", { includeArchived });
  },

  createClient(data) {
    return command("create_client", { input: data });
  },

  updateClient(id, data) {
    return command("update_client", { id, input: data });
  },

  setClientArchived(id, archived) {
    return command("set_client_archived", { id, archived });
  },

  listProjects({ includeInactive = false } = {}) {
    return command("list_projects", { includeInactive });
  },

  createProject(data) {
    return command("create_project", {
      input: {
        name: data.name,
        client_id: data.client,
        active: Boolean(data.active),
      },
    });
  },

  updateProject(id, data) {
    return command("update_project", {
      id,
      input: {
        name: data.name,
        client_id: data.client,
        active: Boolean(data.active),
      },
    });
  },

  setProjectActive(id, active) {
    return command("set_project_active", { id, active });
  },

  listTasks(projectId) {
    return command("list_tasks", { projectId: projectId || null });
  },

  createTask({ project, name }) {
    return command("create_task", { input: { project_id: project, name } });
  },

  deleteTask(id) {
    return command("delete_task", { id });
  },

  listTimeEntries({ start, end, minHours = 0 }) {
    return command("list_time_entries", {
      startDate: start,
      endDate: end,
      minHours,
    });
  },

  createTimeEntry(data) {
    return command("create_time_entry", {
      input: {
        project_id: data.project,
        task_id: data.task ?? null,
        date: data.date,
        hours: data.hours,
        notes: data.notes || "",
        started_at: data.started_at || "",
        ended_at: data.ended_at || "",
      },
    });
  },

  updateTimeEntry(id, data) {
    const input = {};
    if (hasOwn(data, "project")) input.project_id = data.project;
    if (hasOwn(data, "task")) input.task_id = data.task;
    if (hasOwn(data, "date")) input.date = data.date;
    if (hasOwn(data, "hours")) input.hours = data.hours;
    if (hasOwn(data, "notes")) input.notes = data.notes;
    if (hasOwn(data, "started_at")) input.started_at = data.started_at;
    if (hasOwn(data, "ended_at")) input.ended_at = data.ended_at;
    return command("update_time_entry", { id, input });
  },

  deleteTimeEntry(id) {
    return command("delete_time_entry", { id });
  },

  listInvoices() {
    return command("list_invoices");
  },

  updateInvoiceStatus(id, status) {
    return command("update_invoice_status", { id, status });
  },

  deleteInvoice(id) {
    return command("delete_invoice", { id });
  },

  getLastInvoiceNumber() {
    return command("get_last_invoice_number");
  },

  getInvoiceDetail(id) {
    return command("get_invoice_detail", { id });
  },

  listUninvoicedTime({ clientId, dateFrom, dateTo, currentInvoiceId = null }) {
    return command("list_uninvoiced_time", {
      clientId,
      dateFrom,
      dateTo,
      currentInvoiceId,
    });
  },

  saveInvoice(input) {
    return command("save_invoice", {
      input: {
        id: input.id || null,
        invoice_number: input.invoice_number,
        client_id: input.client_id,
        date_from: input.date_from,
        date_to: input.date_to,
        issue_date: input.issue_date,
        due_date: input.due_date,
        po_number: input.po_number,
        subject: input.subject,
        notes: input.notes,
        discount: input.discount,
        currency: input.currency,
        line_items: input.line_items.map((item) => ({
          description: item.description,
          quantity: Number(item.quantity) || 0,
          unit_price: Number(item.unit_price) || 0,
          item_type: item.item_type,
          source_entry_ids: item.source_entry_ids || [],
        })),
      },
    });
  },
};
