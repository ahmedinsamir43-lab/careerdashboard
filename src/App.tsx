import { lazy, Suspense, useEffect } from "react";
import { PreviewBanner, Sidebar, Toasts } from "./components/layout";
import { Spinner, TooltipProvider } from "./components/ui";
import { ApplicationDetailDrawer } from "./features/applications/ApplicationDetail";
import { NewApplicationDialog } from "./features/applications/ApplicationForm";
import { OnboardingDialog } from "./features/settings/SettingsPage";

// Seiten werden erst bei Bedarf geladen (kleinerer Start-Footprint, Recharts nur fürs Dashboard).
const DashboardPage = lazy(() => import("./features/dashboard/DashboardPage").then((m) => ({ default: m.DashboardPage })));
const ApplicationsPage = lazy(() => import("./features/applications/ApplicationsPage").then((m) => ({ default: m.ApplicationsPage })));
const ProfilePage = lazy(() => import("./features/profile/ProfilePage").then((m) => ({ default: m.ProfilePage })));
const DocumentsPage = lazy(() => import("./features/documents/DocumentsPage").then((m) => ({ default: m.DocumentsPage })));
const DiscoveryPage = lazy(() => import("./features/discovery/DiscoveryPage").then((m) => ({ default: m.DiscoveryPage })));
const WorkflowCenter = lazy(() => import("./features/workflows/WorkflowCenter").then((m) => ({ default: m.WorkflowCenter })));
const InterviewCenter = lazy(() => import("./features/interview/InterviewCenter").then((m) => ({ default: m.InterviewCenter })));
const InboxPage = lazy(() => import("./features/inbox/InboxPage").then((m) => ({ default: m.InboxPage })));
const CalendarPage = lazy(() => import("./features/calendar/CalendarPage").then((m) => ({ default: m.CalendarPage })));
const SettingsPage = lazy(() => import("./features/settings/SettingsPage").then((m) => ({ default: m.SettingsPage })));
import { useApp } from "./store";
import { startMonitor } from "./features/discovery/monitor";
import { startAi } from "./features/ai/store";
import { startInbox } from "./features/inbox/sync";
import { startWorkflows } from "./features/workflows/store";

export default function App() {
  const page = useApp((s) => s.page);
  const loadSettings = useApp((s) => s.loadSettings);
  const setNew = useApp((s) => s.setNewApplicationOpen);

  useEffect(() => {
    void loadSettings();
    startMonitor();
    startAi();
    startInbox();
    startWorkflows();
  }, [loadSettings]);

  // Tastenkürzel: Strg+N = neue Bewerbung
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "n") {
        e.preventDefault();
        setNew(true);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [setNew]);

  return (
    <TooltipProvider>
      <div className="flex h-full">
        <Sidebar />
        <main className="flex min-w-0 flex-1 flex-col">
          <PreviewBanner />
          <div className="min-h-0 flex-1">
            <Suspense fallback={<div className="grid h-full place-items-center"><Spinner /></div>}>
              {page === "dashboard" && <DashboardPage />}
              {page === "applications" && <ApplicationsPage />}
              {page === "profile" && <ProfilePage />}
              {page === "documents" && <DocumentsPage />}
              {page === "discovery" && <DiscoveryPage />}
              {page === "inbox" && <InboxPage />}
              {page === "interview" && <InterviewCenter />}
              {page === "calendar" && <CalendarPage />}
              {page === "workflows" && <WorkflowCenter />}
              {page === "settings" && <SettingsPage />}
            </Suspense>
          </div>
        </main>
      </div>
      <NewApplicationDialog />
      <ApplicationDetailDrawer />
      <OnboardingDialog />
      <Toasts />
    </TooltipProvider>
  );
}
