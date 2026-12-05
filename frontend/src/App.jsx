import { Routes, Route, Navigate } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { client } from "./lib/client";
import Login from "./pages/Login";
import Layout from "./components/Layout";
import Clients from "./pages/Clients";
import Projects from "./pages/Projects";
import Timer from "./pages/Timer";
import Reports from "./pages/Reports";
import Invoices from "./pages/Invoices";
import InvoiceEditor from "./pages/InvoiceEditor";
import SyncSettings from "./pages/SyncSettings";
import { Button, ErrorMessage } from "./components/ui";

function SplashScreen() {
  return (
    <div className="min-h-screen bg-gray-50 flex items-center justify-center text-sm text-gray-400">
      Starting...
    </div>
  );
}

function RequireAuth({ children }) {
  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ["auth-status"],
    queryFn: () => client.authStatus(),
  });

  if (isLoading) return <SplashScreen />;
  if (error)
    return (
      <div className="loading-screen">
        <ErrorMessage error={error} retry={refetch} />
      </div>
    );
  if (!data?.initialized || !data?.loggedIn)
    return <Navigate to="/login" replace />;
  return children;
}

function LoginRoute() {
  const { data, isLoading, error, refetch } = useQuery({
    queryKey: ["auth-status"],
    queryFn: () => client.authStatus(),
  });

  if (isLoading) return <SplashScreen />;
  if (error)
    return (
      <div className="loading-screen">
        <ErrorMessage error={error} retry={refetch} />
      </div>
    );
  if (data?.initialized && data?.loggedIn)
    return <Navigate to="/timer" replace />;
  return <Login />;
}

export default function App() {
  return (
    <Routes>
      <Route path="/login" element={<LoginRoute />} />
      <Route
        path="/"
        element={
          <RequireAuth>
            <Layout />
          </RequireAuth>
        }
      >
        <Route index element={<Navigate to="/timer" replace />} />
        <Route path="timer" element={<Timer />} />
        <Route path="sync" element={<SyncSettings />} />
        <Route path="clients" element={<Clients />} />
        <Route path="projects" element={<Projects />} />
        <Route path="reports" element={<Reports />} />
        <Route path="invoices" element={<Invoices />} />
        <Route path="invoices/new" element={<InvoiceEditor />} />
        <Route path="invoices/:id" element={<InvoiceEditor />} />
      </Route>
      <Route
        path="*"
        element={
          <div className="loading-screen">
            <div>
              <h1>Page not found</h1>
              <p>The page you requested is not available.</p>
              <Button onClick={() => window.location.assign("/timer")}>
                Go to time
              </Button>
            </div>
          </div>
        }
      />
    </Routes>
  );
}
