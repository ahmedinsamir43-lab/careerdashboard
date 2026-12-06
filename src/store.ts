import { create } from "zustand";
import { api, errorMessage } from "./lib/api";
import type { Status } from "./lib/types";
import { setLang, t, type Lang } from "./lib/i18n";

export type Page =
  | "dashboard"
  | "applications"
  | "discovery"
  | "profile"
  | "documents"
  | "inbox"
  | "interview"
  | "calendar"
  | "workflows"
  | "analytics"
  | "settings"
  | "portfolio";

export interface Toast {
  id: number;
  kind: "success" | "error" | "info";
  message: string;
}

export type Theme = "dark" | "light";

interface AppState {
  page: Page;
  /** Geöffnete Bewerbungsdetailansicht */
  detailId: number | null;
  /** Im Document Studio geöffnetes Dokument */
  documentId: number | null;
  /** Dokumente-Ansicht: Liste oder Bewerbungsmappen (mit vorgewählter Bewerbung) */
  docTab: "documents" | "bundles";
  bundleFor: number | null;
  openBundles: (applicationId: number | null) => void;
  /** Im Interview Center gewählte Bewerbung */
  interviewAppId: number | null;
  newApplicationOpen: boolean;
  newApplicationStatus: Status;
  /** Zähler, der nach jeder Datenänderung erhöht wird, damit Ansichten neu laden. */
  dataVersion: number;
  toasts: Toast[];
  theme: Theme;
  fontSize: number;
  lang: Lang;
  /** Demo-Modus aktiv (fiktive Daten, externe Aktionen gesperrt) */
  demo: boolean;
  /** Schlanke Ansicht: nur Bewerbungen, Mappen, Analytics (Standard); sonst alle Module */
  slim: boolean;
  setSlim: (slim: boolean) => void;
  settingsLoaded: boolean;
  onboardingDone: boolean;
  navigate: (p: Page) => void;
  openDetail: (id: number | null) => void;
  openDocument: (id: number | null) => void;
  openInterview: (applicationId: number | null) => void;
  setNewApplicationOpen: (o: boolean, status?: Status) => void;
  invalidate: () => void;
  toast: (kind: Toast["kind"], message: string) => void;
  dismissToast: (id: number) => void;
  loadSettings: () => Promise<void>;
  setTheme: (t: Theme) => void;
  setFontSize: (n: number) => void;
  setLanguage: (l: Lang) => void;
  completeOnboarding: () => void;
}

let toastSeq = 0;

function applyAppearance(theme: Theme, fontSize: number) {
  document.documentElement.dataset.theme = theme;
  document.documentElement.style.setProperty("--app-font-size", `${fontSize}px`);
}

export const useApp = create<AppState>((set, get) => ({
  page: "dashboard",
  detailId: null,
  documentId: null,
  docTab: "documents",
  bundleFor: null,
  interviewAppId: null,
  newApplicationOpen: false,
  newApplicationStatus: "draft",
  dataVersion: 0,
  toasts: [],
  theme: "dark",
  fontSize: 14,
  lang: "de",
  demo: false,
  slim: true,
  settingsLoaded: false,
  onboardingDone: true,
  navigate: (page) => set({ page }),
  openDetail: (detailId) => set({ detailId }),
  openDocument: (documentId) => set({ documentId, page: "documents", detailId: null }),
  openBundles: (bundleFor) => set({ docTab: "bundles", bundleFor, documentId: null, page: "documents", detailId: null }),
  openInterview: (interviewAppId) => set({ interviewAppId, page: "interview", detailId: null }),
  setNewApplicationOpen: (newApplicationOpen, status = "draft") => set({ newApplicationOpen, newApplicationStatus: status }),
  invalidate: () => set((s) => ({ dataVersion: s.dataVersion + 1 })),
  toast: (kind, message) => {
    const id = ++toastSeq;
    set((s) => ({ toasts: [...s.toasts.slice(-3), { id, kind, message }] }));
    setTimeout(() => get().dismissToast(id), kind === "error" ? 7000 : 3500);
  },
  dismissToast: (id) => set((s) => ({ toasts: s.toasts.filter((x) => x.id !== id) })),
  loadSettings: async () => {
    try {
      const s = await api.settingsGetAll();
      const theme = s["ui.theme"] === "light" ? "light" : "dark";
      const fontSize = typeof s["ui.font_size"] === "number" ? (s["ui.font_size"] as number) : 14;
      const lang: Lang = s["ui.language"] === "en" ? "en" : "de";
      setLang(lang);
      applyAppearance(theme, fontSize);
      const demo = await api.demoStatus().then((d) => d.enabled).catch(() => false);
      set({ theme, fontSize, lang, demo, slim: s["ui.modules"] !== "full", settingsLoaded: true, onboardingDone: s["onboarding.completed"] === true });
    } catch (e) {
      set({ settingsLoaded: true });
      get().toast("error", t("Einstellungen konnten nicht geladen werden: {error}", { error: errorMessage(e) }));
    }
  },
  setTheme: (theme) => {
    applyAppearance(theme, get().fontSize);
    set({ theme });
    void api.settingsSet("ui.theme", theme);
  },
  setFontSize: (fontSize) => {
    applyAppearance(get().theme, fontSize);
    set({ fontSize });
    void api.settingsSet("ui.font_size", fontSize);
  },
  setLanguage: (lang) => {
    setLang(lang);
    set({ lang });
    void api.settingsSet("ui.language", lang);
  },
  setSlim: (slim) => {
    set({ slim });
    void api.settingsSet("ui.modules", slim ? "slim" : "full");
  },
  completeOnboarding: () => {
    set({ onboardingDone: true });
    void api.settingsSet("onboarding.completed", true);
  },
}));

/** Führt eine Änderung aus, meldet Fehler als Toast und lädt abhängige Ansichten neu. */
export async function mutate<T>(fn: () => Promise<T>, success?: string): Promise<T | undefined> {
  const { toast, invalidate } = useApp.getState();
  try {
    const r = await fn();
    invalidate();
    if (success) toast("success", success);
    return r;
  } catch (e) {
    toast("error", errorMessage(e));
    return undefined;
  }
}
