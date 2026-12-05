export const CURRENCIES = ["USD", "CAD", "EUR", "GBP", "AUD", "NZD"];
export const DUE_LABELS = {
  upon_receipt: "Upon receipt",
  net_15: "Net 15",
  net_30: "Net 30",
  net_45: "Net 45",
  net_60: "Net 60",
};

export function appendImportedTime(items, entries) {
  const seen = new Set(items.flatMap((item) => item.sourceEntryIds || []));
  const groups = new Map();
  for (const entry of entries) {
    if (entry.started_at && !entry.ended_at) continue;
    if (seen.has(entry.id)) continue;
    seen.add(entry.id);
    if (!groups.has(entry.project_id))
      groups.set(entry.project_id, {
        name: entry.project_name,
        hours: 0,
        ids: [],
      });
    const group = groups.get(entry.project_id);
    group.hours += entry.hours || 0;
    group.ids.push(entry.id);
  }
  return [
    ...items,
    ...Array.from(groups.values(), (group) => ({
      _id: `import-${group.ids.join("-")}`,
      description: group.name,
      quantity: Number(group.hours.toFixed(4)),
      unitPrice: 0,
      itemType: "time",
      sourceEntryIds: group.ids,
    })),
  ];
}

function isDate(value) {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value || "")) return false;
  const date = new Date(`${value}T12:00:00Z`);
  return (
    Number.isFinite(date.getTime()) && date.toISOString().slice(0, 10) === value
  );
}

export function validateInvoice(invoice) {
  if (!invoice.client_id || !invoice.invoice_number?.trim())
    return "Choose a client and enter an invoice number.";
  if (!isDate(invoice.issue_date)) return "Enter a valid issue date.";
  if (
    (invoice.date_from && !isDate(invoice.date_from)) ||
    (invoice.date_to && !isDate(invoice.date_to)) ||
    (invoice.date_from &&
      invoice.date_to &&
      invoice.date_from > invoice.date_to)
  )
    return "Check the invoice date range.";
  if (
    !Number.isFinite(invoice.discount) ||
    invoice.discount < 0 ||
    invoice.discount > 100
  )
    return "Discount must be between 0 and 100 percent.";
  if (!CURRENCIES.includes(invoice.currency))
    return "Choose a supported currency.";
  if (!invoice.line_items.length) return "Add at least one line item.";
  for (const item of invoice.line_items) {
    if (!item.description.trim())
      return "Enter a description for every line item.";
    if (!Number.isFinite(item.quantity) || item.quantity <= 0)
      return "Every quantity must be greater than zero.";
    if (
      !Number.isFinite(item.unit_price) ||
      item.unit_price < 0 ||
      !Number.isFinite(item.quantity * item.unit_price)
    )
      return "Every unit price must be a finite, non-negative amount.";
  }
  if (
    !Number.isFinite(
      invoice.line_items.reduce(
        (s, item) => s + item.quantity * item.unit_price,
        0,
      ),
    )
  )
    return "Invoice total is too large.";
  return "";
}

export const escapeHtml = (value) =>
  String(value ?? "").replace(
    /[&<>"']/g,
    (c) =>
      ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[
        c
      ],
  );

export function renderInvoice(invoice, items) {
  const text = escapeHtml;
  const amount = (value) =>
    new Intl.NumberFormat("en-US", {
      style: "currency",
      currency: CURRENCIES.includes(invoice.currency)
        ? invoice.currency
        : "USD",
    }).format(value || 0);
  const subtotal = items.reduce(
    (sum, item) => sum + item.quantity * item.unit_price,
    0,
  );
  const discount = (subtotal * (invoice.discount || 0)) / 100;
  const field = (name, value) =>
    value ? `<div><dt>${name}</dt><dd>${text(value)}</dd></div>` : "";
  return `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Invoice ${text(invoice.invoice_number)}</title>
<style>body{font:14px/1.5 sans-serif;color:#172e36;max-width:760px;margin:auto;padding:48px}h1{font-size:32px;margin-bottom:4px}p{white-space:pre-wrap}dl{display:grid;grid-template-columns:1fr 1fr;gap:16px;margin:32px 0}dt{color:#536771}dd{margin:3px 0 0;overflow-wrap:anywhere}table{border-collapse:collapse;width:100%}th,td{padding:12px 8px;text-align:left;border-bottom:1px solid #dce4e8;overflow-wrap:anywhere}th{border-bottom:2px solid #172e36}td:not(:first-child),th:not(:first-child){text-align:right;font-variant-numeric:tabular-nums}.totals{text-align:right;margin-top:25px}.notes{margin-top:36px;border-top:1px solid #dce4e8;padding-top:16px;white-space:pre-wrap;overflow-wrap:anywhere}tr{break-inside:avoid}thead{display:table-header-group}@page{margin:18mm}@media print{body{padding:0}}@media(max-width:500px){body{padding:20px}dl{grid-template-columns:1fr}table{font-size:12px}}</style></head><body>
<h1>Invoice #${text(invoice.invoice_number)}</h1>${invoice.subject ? `<p>${text(invoice.subject)}</p>` : ""}
<dl>${field("Bill to", invoice.client_name)}${field("Issued", invoice.issue_date)}${field("Due", DUE_LABELS[invoice.due_date] || invoice.due_date)}${field("PO number", invoice.po_number)}${field("Period", invoice.date_from ? `${invoice.date_from} - ${invoice.date_to}` : "")}${field("Currency", invoice.currency)}</dl>
<table><thead><tr><th>Description</th><th>Quantity</th><th>Unit price</th><th>Amount</th></tr></thead><tbody>${items.map((item) => `<tr><td>${text(item.description)}</td><td>${text(item.quantity)}</td><td>${amount(item.unit_price)}</td><td>${amount(item.quantity * item.unit_price)}</td></tr>`).join("")}</tbody></table>
<div class="totals"><p>Subtotal: ${amount(subtotal)}</p>${invoice.discount ? `<p>Discount (${text(invoice.discount)}%): ${amount(discount)}</p>` : ""}<h2>Amount due: ${amount(subtotal - discount)}</h2></div>${invoice.notes ? `<div class="notes">${text(invoice.notes)}</div>` : ""}</body></html>`;
}
