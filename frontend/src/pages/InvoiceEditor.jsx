import { useEffect, useRef, useState } from "react";
import { Link, useBlocker, useNavigate, useParams } from "react-router-dom";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { client } from "../lib/client";
import {
  appendImportedTime,
  CURRENCIES,
  DUE_LABELS,
  renderInvoice,
  validateInvoice,
} from "../lib/invoice";
import { localDate } from "../lib/dates";
import { openPrintPreview } from "../lib/print";
import {
  Button,
  Empty,
  ErrorMessage,
  Field,
  PageHeader,
  QueryState,
} from "../components/ui";

function nextNumber(last) {
  const n = Number.parseInt(last, 10);
  return String(Number.isFinite(n) ? n + 1 : 101);
}
export default function InvoiceEditor() {
  const { id } = useParams();
  const detail = useQuery({
    queryKey: ["invoice", id],
    queryFn: () => client.getInvoiceDetail(id),
    enabled: Boolean(id),
    refetchOnWindowFocus: false,
  });
  const last = useQuery({
    queryKey: ["last_invoice"],
    queryFn: () => client.getLastInvoiceNumber(),
    enabled: !id,
  });
  return (
    <QueryState query={id ? detail : last}>
      <InvoiceForm
        key={id || "new"}
        id={id}
        initial={detail.data}
        nextInvoiceNumber={nextNumber(last.data)}
      />
    </QueryState>
  );
}

function InvoiceForm({ id, initial, nextInvoiceNumber }) {
  const navigate = useNavigate(),
    qc = useQueryClient();
  const allowNavigation = useRef(false);
  const discardDialog = useRef(null);
  const [form, setForm] = useState(() => ({
    invoice_number: nextInvoiceNumber,
    client_id: "",
    date_from: "",
    date_to: localDate(),
    issue_date: localDate(),
    due_date: "upon_receipt",
    po_number: "",
    subject: "",
    notes: "",
    discount: 0,
    currency: "USD",
    ...initial?.invoice,
  }));
  const [items, setItems] = useState(() =>
    (initial?.line_items || []).map((li) => ({
      _id: li.id,
      description: li.description,
      quantity: li.quantity,
      unitPrice: li.unit_price,
      itemType: li.item_type,
      sourceEntryIds: li.source_entry_ids || [],
    })),
  );
  const [baseline, setBaseline] = useState(() =>
    JSON.stringify({ form, items }),
  );
  const [saving, setSaving] = useState(false),
    [importing, setImporting] = useState(false);
  const [error, setError] = useState(""),
    [message, setMessage] = useState("");
  const dirty = JSON.stringify({ form, items }) !== baseline;
  const clients = useQuery({
    queryKey: ["clients", "including-archived"],
    queryFn: () => client.listClients({ includeArchived: true }),
  });
  const selectedClient = (clients.data || []).find(
    (c) => c.id === form.client_id,
  );
  const blocker = useBlocker(
    ({ currentLocation, nextLocation }) =>
      !allowNavigation.current &&
      (dirty || saving || importing) &&
      currentLocation.pathname !== nextLocation.pathname,
  );
  useEffect(() => {
    if (blocker.state === "blocked") {
      if (!discardDialog.current.open) discardDialog.current.showModal();
    } else {
      discardDialog.current.close();
    }
  }, [blocker]);
  useEffect(() => {
    if (!dirty && !saving) return;
    const beforeUnload = (event) => {
      event.preventDefault();
      event.returnValue = "";
    };
    window.addEventListener("beforeunload", beforeUnload);
    return () => window.removeEventListener("beforeunload", beforeUnload);
  }, [dirty, saving]);
  function change(key, value) {
    if (
      key === "client_id" &&
      value !== form.client_id &&
      items.some((li) => li.sourceEntryIds.length)
    ) {
      if (
        !window.confirm(
          "Changing client removes linked time items. Manual items will be kept. Continue?",
        )
      )
        return;
      setItems((rows) => rows.filter((li) => !li.sourceEntryIds.length));
    }
    setForm((f) => ({ ...f, [key]: value }));
    setError("");
    setMessage("");
  }
  function changeItem(rowId, key, value) {
    setItems((rows) =>
      rows.map((li) => (li._id === rowId ? { ...li, [key]: value } : li)),
    );
    setError("");
    setMessage("");
  }
  function payload() {
    return {
      ...form,
      id,
      discount: Number(form.discount),
      line_items: items.map((li) => ({
        description: li.description,
        quantity: li.quantity === "" ? NaN : Number(li.quantity),
        unit_price: li.unitPrice === "" ? NaN : Number(li.unitPrice),
        item_type: li.itemType,
        source_entry_ids: li.sourceEntryIds,
      })),
    };
  }
  async function importTime() {
    if (form.date_from > form.date_to) {
      setError("Start date must be on or before end date.");
      return;
    }
    setImporting(true);
    setError("");
    setMessage("");
    try {
      const entries = await client.listUninvoicedTime({
        clientId: form.client_id,
        dateFrom: form.date_from,
        dateTo: form.date_to,
        currentInvoiceId: id || null,
      });
      const next = appendImportedTime(items, entries);
      setItems(next);
      setMessage(
        next.length === items.length
          ? "No additional uninvoiced entries in this range."
          : `Added ${next.length - items.length} project line(s). Existing items and rates were kept. Set rates for new rows.`,
      );
    } catch (err) {
      setError(err?.message || String(err));
    } finally {
      setImporting(false);
    }
  }
  async function save() {
    const data = payload(),
      invalid = validateInvoice(data);
    if (invalid) {
      setError(invalid);
      return;
    }
    setSaving(true);
    setError("");
    setMessage("");
    try {
      const invoiceId = await client.saveInvoice(data);
      setBaseline(JSON.stringify({ form, items }));
      allowNavigation.current = true;
      await qc.invalidateQueries({ queryKey: ["invoices"] });
      await qc.invalidateQueries({ queryKey: ["invoice", invoiceId] });
      await qc.invalidateQueries({ queryKey: ["last_invoice"] });
      setMessage("Invoice saved.");
      navigate(`/invoices/${invoiceId}`, { replace: !id });
    } catch (err) {
      setError(
        `Could not save invoice. Your edits are still here. ${err?.message || String(err)}`,
      );
    } finally {
      setSaving(false);
      allowNavigation.current = false;
    }
  }
  async function print() {
    const data = payload(),
      invalid = validateInvoice(data);
    if (invalid) {
      setError(invalid);
      return;
    }
    try {
      await openPrintPreview(
        renderInvoice(
          {
            ...data,
            client_name:
              selectedClient?.name || initial?.invoice?.client_name || "",
          },
          data.line_items,
        ),
      );
    } catch (err) {
      setError(`Could not open print preview. ${err?.message || String(err)}`);
    }
  }
  const subtotal = items.reduce(
    (s, li) => s + (Number(li.quantity) || 0) * (Number(li.unitPrice) || 0),
    0,
  );
  const total = subtotal * (1 - (Number(form.discount) || 0) / 100);
  const money = (value) =>
    new Intl.NumberFormat("en-US", {
      style: "currency",
      currency: CURRENCIES.includes(form.currency) ? form.currency : "USD",
    }).format(value);
  const control = (key, label, type = "text", extra = {}) => (
    <Field label={label}>
      <input
        type={type}
        value={form[key]}
        onChange={(e) => change(key, e.target.value)}
        {...extra}
      />
    </Field>
  );
  return (
    <>
      <p className="breadcrumb">
        <Link to="/invoices">Invoices</Link> / {form.invoice_number}
        {dirty ? " · Unsaved changes" : ""}
      </p>
      <PageHeader
        title={id ? `Invoice #${form.invoice_number}` : "New invoice"}
        subtitle="A clear, considered finish to your work."
      >
        <Button onClick={() => navigate("/invoices")} disabled={saving}>
          Close
        </Button>
        <Button onClick={print} disabled={saving || importing}>
          Print / PDF
        </Button>
      </PageHeader>
      <ErrorMessage error={error} />
      {message && (
        <p className="notice" role="status">
          {message}
        </p>
      )}
      <fieldset className="invoice-fieldset" disabled={saving || importing}>
        <div className="invoice-editor">
          <section className="surface">
            <div className="editor-section">
              <h2>Invoice details</h2>
              <ErrorMessage
                error={clients.error}
                retry={() => clients.refetch()}
              />
              <div className="form-grid">
                <Field label="Bill to">
                  <select
                    value={form.client_id}
                    onChange={(e) => change("client_id", e.target.value)}
                  >
                    <option value="">Choose a client</option>
                    {(clients.data || [])
                      .filter((c) => !c.archived || c.id === form.client_id)
                      .map((c) => (
                        <option key={c.id} value={c.id}>
                          {c.name}
                          {c.archived ? " (archived)" : ""}
                        </option>
                      ))}
                  </select>
                </Field>
                {control("invoice_number", "Invoice number")}
                {control("issue_date", "Issue date", "date")}
                <Field label="Due">
                  <select
                    value={form.due_date}
                    onChange={(e) => change("due_date", e.target.value)}
                  >
                    {Object.entries(DUE_LABELS).map(([value, label]) => (
                      <option key={value} value={value}>
                        {label}
                      </option>
                    ))}
                    {form.due_date && !DUE_LABELS[form.due_date] && (
                      <option value={form.due_date}>{form.due_date}</option>
                    )}
                  </select>
                </Field>
                {control("po_number", "PO number (optional)")}
                {control("subject", "Subject (optional)")}
              </div>
              <div className="import-panel">
                <h3>Bring your tracked time with you.</h3>
                <p>
                  Import uninvoiced time for this client. Existing items and
                  rates stay intact.
                </p>
                <div className="import-fields">
                  {control("date_from", "From", "date")}
                  {control("date_to", "To", "date")}
                  <Button
                    icon="plus"
                    onClick={importTime}
                    disabled={
                      !form.client_id ||
                      !form.date_from ||
                      !form.date_to ||
                      importing
                    }
                  >
                    {importing ? "Importing..." : "Import time"}
                  </Button>
                </div>
              </div>
            </div>
            <div className="editor-section">
              <h2>Line items</h2>
              {!items.length && (
                <Empty title="No line items yet.">
                  Import tracked time or add an item below.
                </Empty>
              )}
              {items.map((li, index) => (
                <div className="invoice-line" key={li._id}>
                  <Field
                    label={`Item ${index + 1}: description`}
                    className="line-description"
                  >
                    <input
                      value={li.description}
                      onChange={(e) =>
                        changeItem(li._id, "description", e.target.value)
                      }
                    />
                  </Field>
                  <Field label="Type">
                    <select
                      aria-label={`Item ${index + 1} type`}
                      value={li.itemType}
                      onChange={(e) =>
                        changeItem(li._id, "itemType", e.target.value)
                      }
                    >
                      {["service", "time", "expense"].map((type) => (
                        <option key={type} value={type}>
                          {type}
                        </option>
                      ))}
                    </select>
                  </Field>
                  <Field label="Quantity">
                    <input
                      aria-label={`Item ${index + 1} quantity`}
                      type="number"
                      min="0.0001"
                      step="any"
                      value={li.quantity}
                      onChange={(e) =>
                        changeItem(li._id, "quantity", e.target.value)
                      }
                    />
                  </Field>
                  <Field label="Unit price">
                    <input
                      aria-label={`Item ${index + 1} unit price`}
                      type="number"
                      min="0"
                      step="any"
                      value={li.unitPrice}
                      onChange={(e) =>
                        changeItem(li._id, "unitPrice", e.target.value)
                      }
                    />
                  </Field>
                  <div className="line-amount">
                    <span>Amount</span>
                    <strong>
                      {money(
                        (Number(li.quantity) || 0) *
                          (Number(li.unitPrice) || 0),
                      )}
                    </strong>
                  </div>
                  <Button
                    icon="trash"
                    variant="quiet danger"
                    aria-label={`Remove item ${index + 1}`}
                    onClick={() => {
                      if (
                        !li.description ||
                        window.confirm("Remove this line item?")
                      )
                        setItems((rows) =>
                          rows.filter((row) => row._id !== li._id),
                        );
                    }}
                  />
                </div>
              ))}
              <Button
                icon="plus"
                variant="quiet"
                onClick={() =>
                  setItems((rows) => [
                    ...rows,
                    {
                      _id: crypto.randomUUID(),
                      description: "",
                      quantity: 1,
                      unitPrice: 0,
                      itemType: "service",
                      sourceEntryIds: [],
                    },
                  ])
                }
              >
                Add line item
              </Button>
            </div>
            <div className="editor-section">
              <h2>A final note</h2>
              <Field
                label="Notes (optional, printed exactly as entered)"
                hint="Plain text. Include your own payment instructions if needed; blank notes stay blank."
              >
                <textarea
                  value={form.notes}
                  onChange={(e) => change("notes", e.target.value)}
                  rows={5}
                />
              </Field>
            </div>
          </section>
          <aside className="surface invoice-summary">
            <h2>Invoice summary</h2>
            <span className={`badge ${form.status || "draft"}`}>
              {form.status || "draft"}
            </span>
            <Field label="Currency">
              <select
                value={form.currency}
                onChange={(e) => change("currency", e.target.value)}
              >
                {CURRENCIES.map((c) => (
                  <option key={c}>{c}</option>
                ))}
              </select>
            </Field>
            <div className="summary-line">
              <span>Subtotal</span>
              <strong>{money(subtotal)}</strong>
            </div>
            {control("discount", "Discount (%)", "number", {
              min: 0,
              max: 100,
              step: "any",
            })}
            <div className="summary-line grand-total">
              <span>Amount due</span>
              <strong>{money(total)}</strong>
            </div>
            <Button
              variant="primary"
              onClick={save}
              disabled={saving || importing}
            >
              {saving ? "Saving..." : "Save invoice"}
            </Button>
            <p className="hint">
              {dirty
                ? "You have unsaved changes."
                : id
                  ? "Changes saved locally."
                  : "Not saved yet."}
            </p>
          </aside>
        </div>
      </fieldset>
      <dialog
        ref={discardDialog}
        className="discard-dialog"
        aria-labelledby="discard-title"
        onCancel={(event) => {
          event.preventDefault();
          blocker.reset();
        }}
      >
        <h2 id="discard-title">Discard invoice changes?</h2>
        <p>
          {saving || importing
            ? "An operation is still in progress. Keep this page open until it completes."
            : "Your changes have not been saved. Keep editing to preserve them."}
        </p>
        <div className="actions">
          <Button autoFocus onClick={() => blocker.reset()}>
            Keep editing
          </Button>
          <Button
            disabled={saving || importing}
            variant="danger"
            onClick={() => blocker.proceed()}
          >
            Discard changes
          </Button>
        </div>
      </dialog>
    </>
  );
}
