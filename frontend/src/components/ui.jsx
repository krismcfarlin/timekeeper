import { cloneElement, useId } from "react";

const paths = {
  timer: (
    <>
      <circle cx="12" cy="13" r="8" />
      <path d="M12 9v4l3 2M9 2h6M12 2v3" />
    </>
  ),
  clients: (
    <>
      <circle cx="9" cy="7" r="4" />
      <path d="M2 21v-2a4 4 0 0 1 4-4h6a4 4 0 0 1 4 4v2M16 3a4 4 0 0 1 0 8M22 21v-2a4 4 0 0 0-3-4" />
    </>
  ),
  projects: (
    <path d="M3 7V5a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7z" />
  ),
  reports: <path d="M4 3v18h17M9 16v-5M14 16V6M19 16v-8" />,
  invoices: <path d="M6 3h12v18l-3-2-3 2-3-2-3 2V3zM9 7h6M9 11h6M9 15h3" />,
  plus: <path d="M12 5v14M5 12h14" />,
  prev: <path d="m14 6-6 6 6 6" />,
  next: <path d="m10 6 6 6-6 6" />,
  play: <path d="m8 4 12 8-12 8V4z" />,
  pause: <path d="M8 5v14M16 5v14" />,
  stop: <rect x="5" y="5" width="14" height="14" rx="2" />,
  edit: <path d="m16 3 5 5-12 12-6 1 1-6L16 3zM13 6l5 5" />,
  trash: <path d="M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7M14 10v7" />,
  logout: <path d="M9 3H4v18h5M9 12h12m-4-4 4 4-4 4" />,
  check: <path d="m5 12 4 4L19 6" />,
  download: <path d="M12 3v12m-5-5 5 5 5-5M4 16v5h16v-5" />,
};
export function Icon({ name, ...props }) {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true" {...props}>
      {paths[name] || paths.check}
    </svg>
  );
}
export function Button({
  children,
  icon,
  variant = "",
  className = "",
  type = "button",
  ...props
}) {
  return (
    <button type={type} className={`button ${variant} ${className}`} {...props}>
      {icon && <Icon name={icon} />}
      {children}
    </button>
  );
}
export function Field({ label, children, className = "", hint }) {
  const generated = useId();
  const id = children.props.id || generated;
  return (
    <div className={`field ${className}`}>
      <label htmlFor={id}>{label}</label>
      {cloneElement(children, {
        id,
        "aria-describedby": hint ? `${id}-hint` : undefined,
      })}
      {hint && (
        <p id={`${id}-hint`} className="hint">
          {hint}
        </p>
      )}
    </div>
  );
}
export function PageHeader({ title, subtitle, children }) {
  return (
    <div className="page-heading">
      <div>
        <h1>{title}</h1>
        {subtitle && <p className="subtitle">{subtitle}</p>}
      </div>
      <div className="actions">{children}</div>
    </div>
  );
}
export function ErrorMessage({ error, retry }) {
  if (!error) return null;
  return (
    <div className="error-message" role="alert">
      <span>{error?.message || String(error)}</span>
      {retry && <Button onClick={retry}>Retry</Button>}
    </div>
  );
}
export function QueryState({ query, children }) {
  if (query.isPending)
    return (
      <p className="empty" role="status">
        Loading your records...
      </p>
    );
  if (query.isError)
    return <ErrorMessage error={query.error} retry={() => query.refetch()} />;
  return children;
}
export function Empty({ title, children }) {
  return (
    <div className="empty">
      <h2>{title}</h2>
      {children && <p>{children}</p>}
    </div>
  );
}
export function Segments({ values, value, onChange, label }) {
  return (
    <div className="segments" role="group" aria-label={label}>
      {values.map((option) => (
        <Button
          key={option}
          aria-pressed={value === option}
          className={value === option ? "selected" : ""}
          onClick={() => onChange(option)}
        >
          {option}
        </Button>
      ))}
    </div>
  );
}
