import { useState } from "react";
import { Link, useNavigate } from "react-router-dom";
import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { client } from "../lib/client";
import { renderInvoice } from "../lib/invoice";
import { openPrintPreview } from "../lib/print";
import {
  Button,
  Empty,
  ErrorMessage,
  PageHeader,
  QueryState,
  Segments,
} from "../components/ui";

export default function Invoices() {
  const navigate = useNavigate(),
    qc = useQueryClient();
  const [tab, setTab] = useState("All"),
    [search, setSearch] = useState("");
  const [printError, setPrintError] = useState(""),
    [printing, setPrinting] = useState(null);
  const [notice, setNotice] = useState("");
  const invoices = useQuery({
    queryKey: ["invoices"],
    queryFn: () => client.listInvoices(),
  });
  const update = useMutation({
    mutationFn: ({ id, status }) => client.updateInvoiceStatus(id, status),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["invoices"] });
      setNotice("Invoice status saved.");
    },
  });
  const remove = useMutation({
    mutationFn: (id) => client.deleteInvoice(id),
    onSuccess: () => {
      qc.invalidateQueries({ queryKey: ["invoices"] });
      qc.invalidateQueries({ queryKey: ["week_entries"] });
      setNotice("Invoice deleted. Its tracked time can be invoiced again.");
    },
  });
  async function print(inv) {
    setPrintError("");
    setPrinting(inv.id);
    try {
      const detail = await client.getInvoiceDetail(inv.id);
      await openPrintPreview(renderInvoice(detail.invoice, detail.line_items));
    } catch (error) {
      setPrintError(error?.message || String(error));
    } finally {
      setPrinting(null);
    }
  }
  const all = invoices.data || [];
  const rows = all.filter(
    (inv) =>
      (tab === "All" || inv.status === tab.toLowerCase()) &&
      `${inv.invoice_number} ${inv.client_name} ${inv.subject}`
        .toLowerCase()
        .includes(search.toLowerCase()),
  );
  // Currency totals must never combine unlike monetary units.
  const outstanding = Object.groupBy
    ? Object.groupBy(
        all.filter((inv) => inv.status === "sent"),
        (inv) => inv.currency,
      )
    : all
        .filter((inv) => inv.status === "sent")
        .reduce(
          (groups, inv) => ({
            ...groups,
            [inv.currency]: [...(groups[inv.currency] || []), inv],
          }),
          {},
        );
  const money = (value, currency) =>
    new Intl.NumberFormat("en-US", { style: "currency", currency }).format(
      value,
    );
  return (
    <>
      <PageHeader title="Invoices" subtitle="From good work to getting paid.">
        <Button
          variant="primary"
          icon="plus"
          onClick={() => navigate("/invoices/new")}
        >
          New invoice
        </Button>
      </PageHeader>
      <div className="invoice-overview">
        {Object.entries(outstanding).map(([currency, list]) => (
          <p key={currency}>
            Outstanding ({currency}){" "}
            <strong>
              {money(
                list.reduce((s, i) => s + i.total, 0),
                currency,
              )}
            </strong>
          </p>
        ))}
        <p>
          Drafts{" "}
          <strong>{all.filter((i) => i.status === "draft").length}</strong>
        </p>
      </div>
      <div className="list-filters">
        <Segments
          values={["All", "Draft", "Sent", "Paid"]}
          value={tab}
          onChange={setTab}
          label="Invoice status"
        />
        <input
          className="search"
          aria-label="Search invoices"
          placeholder="Search invoices or clients"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />
      </div>
      <ErrorMessage error={update.error || remove.error || printError} />
      {notice && (
        <p className="notice" role="status">
          {notice}
        </p>
      )}
      <section className="surface">
        <QueryState query={invoices}>
          {rows.length ? (
            <table className="invoice-table">
              <thead>
                <tr>
                  <th>Invoice</th>
                  <th>Client</th>
                  <th>Issued</th>
                  <th>Status</th>
                  <th className="number">Amount</th>
                  <th>Actions</th>
                </tr>
              </thead>
              <tbody>
                {rows.map((inv) => (
                  <tr key={inv.id}>
                    <td>
                      <Link
                        to={`/invoices/${inv.id}`}
                        className="invoice-number"
                      >
                        #{inv.invoice_number}
                      </Link>
                      <p className="hint">{inv.subject}</p>
                    </td>
                    <td>{inv.client_name}</td>
                    <td>{inv.issue_date}</td>
                    <td>
                      <label className="sr-only" htmlFor={`status-${inv.id}`}>
                        Status for invoice {inv.invoice_number}
                      </label>
                      <select
                        id={`status-${inv.id}`}
                        className={`status-select ${inv.status}`}
                        value={inv.status}
                        disabled={update.isPending}
                        onChange={(e) =>
                          update.mutate({ id: inv.id, status: e.target.value })
                        }
                      >
                        {["draft", "sent", "paid"].map((s) => (
                          <option key={s} value={s}>
                            {s}
                          </option>
                        ))}
                      </select>
                    </td>
                    <td className="number">
                      <strong>{money(inv.total, inv.currency)}</strong>
                    </td>
                    <td>
                      <div className="actions">
                        <Button
                          icon="edit"
                          aria-label={`Edit invoice ${inv.invoice_number}`}
                          onClick={() => navigate(`/invoices/${inv.id}`)}
                        />
                        <Button
                          disabled={printing === inv.id}
                          onClick={() => print(inv)}
                        >
                          {printing === inv.id ? "Opening..." : "PDF"}
                        </Button>
                        <Button
                          icon="trash"
                          variant="quiet danger"
                          disabled={remove.isPending}
                          aria-label={`Delete invoice ${inv.invoice_number}`}
                          onClick={() => {
                            if (
                              window.confirm(
                                `Delete invoice #${inv.invoice_number}? This cannot be undone.`,
                              )
                            )
                              remove.mutate(inv.id);
                          }}
                        />
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          ) : (
            <Empty title="No invoices here.">
              Change your filter or create an invoice from your tracked work.
            </Empty>
          )}
        </QueryState>
      </section>
    </>
  );
}
