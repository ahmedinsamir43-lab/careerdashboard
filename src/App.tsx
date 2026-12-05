import { useEffect } from "react";
import { PreviewBanner, Sidebar, Toasts } from "./components/layout";
import { TooltipProvider } from "./components/ui";
import { ApplicationDetailDrawer } from "./features/applications/ApplicationDetail";
import { NewApplicationDialog } from "./features/applications/ApplicationForm";
import { ApplicationsPage } from "./features/applications/ApplicationsPage";
import { DashboardPage } from "./features/dashboard/DashboardPage";
import { ProfilePage } from "./features/profile/ProfilePage";
import { OnboardingDialog, SettingsPage } from "./features/settings/SettingsPage";
import { useApp } from "./store";

export default function App() {
  const page = useApp((s) => s.page);
  const loadSettings = useApp((s) => s.loadSettings);
  const setNew = useApp((s) => s.setNewApplicationOpen);

  useEffect(() => {
    void loadSettings();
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
            {page === "dashboard" && <DashboardPage />}
            {page === "applications" && <ApplicationsPage />}
            {page === "profile" && <ProfilePage />}
            {page === "settings" && <SettingsPage />}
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
