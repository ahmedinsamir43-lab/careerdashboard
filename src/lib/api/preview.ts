/**
 * Browser-Vorschau-Backend (nur Entwicklung/UI-Tests, NICHT Teil der Desktop-App-Datenhaltung).
 * Bildet die Semantik der Rust-Commands vereinfacht nach und speichert in localStorage.
 * Die verbindliche Logik inkl. Validierung liegt in `src-tauri/src/db`.
 */
import type { Backend, Data, Filter } from "./index";
import type {
  ApplicationDetail,
  ApplicationOverview,
  EntityName,
  Status,
  StatusHistoryEntry,
} from "../types";
import { STATUS_ORDER } from "../domain/status";
import { t } from "../i18n";

type Row = Record<string, unknown> & { id: number };

interface Store {
  seq: number;
  tables: Record<string, Row[]>;
  settings: Record<string, unknown>;
}

const KEY = "careeros.preview.v1";

const DEFAULTS: Record<string, Data> = {
  education: { degree: "", field: "", location: "", start_date: null, end_date: null, current: false, grade: "", description: "", sort_order: 0 },
  experience: { location: "", employment_type: "", start_date: null, end_date: null, current: false, description: "", problem: "", task: "", approach: "", methods: "", technologies: "", result: "", impact: "", sort_order: 0 },
  project: { role: "", context: "", start_date: null, end_date: null, problem: "", approach: "", methods: "", technologies: "", result: "", impact: "", url: "", sort_order: 0 },
  certificate: { issuer: "", issued_on: null, expires_on: null, url: "", sort_order: 0 },
  skill: { category: "domain", level: 3, years: null, keywords: "", sort_order: 0 },
  language: { level: "B2", sort_order: 0 },
  company: { website: "", industry: "", size: "", location: "", description: "", notes: "" },
  note: {},
  task: { application_id: null, description: "", due_on: null, priority: 2, done: false, done_at: null },
  document: { application_id: null, is_master: false, parent_id: null, mode: "visual", model: "{}", latex_source: "", trusted: true, last_compiled_at: null, last_compile_ok: null },
  document_version: { label: "", latex: "" },
  template: { kind: "cv", engine: "pdflatex", mapping: "{}", notes: "" },
  search_profile: { titles: "[]", keywords: "", regions: "[]", radius_km: 25, remote: "any", salary_min: null, industries: "", career_level: "", employment_types: "[]", exclude_keywords: "", exclude_companies: "", sources: "[]", schedule: "manual", enabled: true, last_run_at: null },
  watchlist: { company_id: null, ats: "url", ats_token: "", careers_url: "", notes: "", enabled: true, last_checked_at: null, last_status: "" },
  appointment: { application_id: null, kind: "interview", ends_at: null, location: "", notes: "" },
  application: {
    location: "", remote_type: "onsite", employment_type: "", career_level: "", source: "", job_url: "",
    job_description: "", salary_min: null, salary_max: null, salary_currency: "EUR", priority: 2,
    match_score: null, applied_on: null, deadline: null, contact_name: "", contact_email: "",
    contact_phone: "", notes: "", archived: false,
  },
};

const PROFILE: Data = {
  id: 1, first_name: "", last_name: "", headline: "", email: "", phone: "", street: "", postal_code: "",
  city: "", country: "", birth_date: null, website: "", linkedin: "", github: "", summary: "",
  career_goals: "", interests: "", salary_min: null, salary_max: null, salary_currency: "EUR",
  preferred_regions: "", remote_preference: "any",
};

const PREVIEW_MODES = [
  { key: "eco" as const, label: "Eco", description: "Kleiner Kontext, 2 Threads, Modell wird nach jedem Auftrag entladen.", num_ctx: 2048, num_thread: 2, keep_alive: "0", min_free_mb: 1500 },
  { key: "balanced" as const, label: "Balanced", description: "Standard: mittlerer Kontext, 4 Threads, Modell bleibt 2 Minuten geladen.", num_ctx: 4096, num_thread: 4, keep_alive: "2m", min_free_mb: 1000 },
  { key: "performance" as const, label: "Performance", description: "Großer Kontext, alle Threads, Modell bleibt 10 Minuten geladen.", num_ctx: 8192, num_thread: null, keep_alive: "10m", min_free_mb: 600 },
];

/** Meldung für Funktionen ohne Vorschau-Entsprechung; `what` wird beim Aufruf übersetzt. */
const desktopOnly = (what: string) => ({ code: "validation", message: t("{what} sind nur in der Desktop-App verfügbar", { what }) });

/** Spiegel des Rust-Quellenregisters für die Vorschau (nur Anzeige). */
const PREVIEW_SOURCES = [
  { key: "ba", name: "Bundesagentur für Arbeit (Jobsuche-API)", kind: "api", access: "automated", verified: false, assist_url: null },
  { key: "watchlist", name: "Unternehmens-Karriereseiten (Watchlist)", kind: "ats", access: "automated", verified: false, assist_url: null },
  { key: "rss", name: "RSS-/Atom-Feeds", kind: "rss", access: "automated", verified: true, assist_url: null },
  { key: "mail", name: "Job-Alert-E-Mails", kind: "mail", access: "import", verified: true, assist_url: null },
  { key: "indeed", name: "Indeed", kind: "portal", access: "import_only", verified: false, assist_url: "https://de.indeed.com/jobs?q={q}&l={l}&radius={r}" },
  { key: "mcp", name: "MCP-Connector (Import)", kind: "mcp", access: "import", verified: true, assist_url: null },
  { key: "manual", name: "Manuell (URL/Text)", kind: "manual", access: "import", verified: true, assist_url: null },
] as const;

const TABLE: Partial<Record<EntityName | "application", string>> = {};

function now() {
  return new Date().toISOString();
}

function localDate() {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

function load(): Store {
  try {
    const raw = globalThis.localStorage?.getItem(KEY);
    if (raw) return JSON.parse(raw) as Store;
  } catch {
    /* ignorieren */
  }
  return { seq: 0, tables: { profile: [{ ...PROFILE, id: 1, updated_at: now() } as Row] }, settings: {} };
}

export function createPreviewBackend(): Backend {
  let db = load();
  let assets: { id: number; document_id: number; name: string; mime: string; size: number; data: Uint8Array }[] = [];
  const save = () => {
    try {
      globalThis.localStorage?.setItem(KEY, JSON.stringify(db));
    } catch {
      /* Speicher voll – Vorschau bleibt im RAM */
    }
  };
  const tbl = (name: string) => (db.tables[TABLE[name as EntityName] ?? name] ??= []);
  const find = (name: string, id: number) => {
    const row = tbl(name).find((r) => r.id === id);
    if (!row) throw { code: "not_found", message: t("Nicht gefunden: {name} #{id}", { name, id }) };
    return row;
  };
  const clone = <T>(v: T): T => JSON.parse(JSON.stringify(v)) as T;
  const insert = (name: string, data: Data): Row => {
    const row = { ...DEFAULTS[name], ...data, id: ++db.seq, created_at: now(), updated_at: now() } as Row;
    tbl(name).push(row);
    return row;
  };

  const ensureCompany = (name: string) => {
    const n = name.trim();
    if (!n) throw { code: "validation", message: t("Ungültige Eingabe: Unternehmensname fehlt") };
    const c = tbl("company").find((r) => String(r.name).toLowerCase() === n.toLowerCase());
    return c ? c.id : insert("company", { name: n }).id;
  };

  const history = (id: number, from: Status | null, to: Status, note = "") => {
    insert("status_history", { application_id: id, from_status: from, to_status: to, changed_at: now(), source: "manual", note });
    const app = find("application", id);
    if (to !== "draft" && to !== "withdrawn" && !app.applied_on) app.applied_on = localDate();
  };

  const overviewRow = (a: Row): ApplicationDetail => {
    const nowLocal = new Date().toISOString().slice(0, 16);
    const tasks = tbl("task").filter((x) => x.application_id === a.id);
    const appts = tbl("appointment")
      .filter((x) => x.application_id === a.id && String(x.starts_at) >= nowLocal)
      .map((x) => String(x.starts_at))
      .sort();
    const hist = tbl("status_history").filter((h) => h.application_id === a.id);
    const company = tbl("company").find((c) => c.id === a.company_id);
    return clone({
      ...a,
      company_name: company?.name ?? "",
      has_job_description: Boolean(a.job_description),
      open_tasks: tasks.filter((x) => !x.done).length,
      total_tasks: tasks.length,
      notes_count: tbl("note").filter((n) => n.application_id === a.id).length,
      documents_count: tbl("document").filter((d) => d.application_id === a.id).length,
      next_appointment: appts[0] ?? null,
      status_changed_at: hist.length ? String(hist[hist.length - 1].changed_at) : null,
      reached_interview: hist.some((h) => ["interview", "second_interview", "offer", "accepted"].includes(String(h.to_status))),
      reached_second_interview: hist.some((h) => ["second_interview", "offer", "accepted"].includes(String(h.to_status))),
    }) as unknown as ApplicationDetail;
  };

  const nextOrder = (status: string) =>
    Math.max(0, ...tbl("application").filter((a) => a.status === status && !a.archived).map((a) => Number(a.sort_order))) + 1;

  const pickAppFields = (data: Data) => {
    const out = { ...data };
    if (typeof out.company_name === "string") {
      out.company_id = ensureCompany(out.company_name);
      delete out.company_name;
    }
    return out;
  };

  const backend: Backend = {
    kind: "preview",
    async list(entity, filter?: Filter) {
      let rows = tbl(entity);
      if (filter) rows = rows.filter((r) => Object.entries(filter).every(([k, v]) => (r[k] ?? null) === v));
      if (entity === "status_history") rows = [...rows].sort((a, b) => String(a.changed_at).localeCompare(String(b.changed_at)));
      else if (entity === "appointment") rows = [...rows].sort((a, b) => String(a.starts_at).localeCompare(String(b.starts_at)));
      else if (entity === "note" || entity === "document_version") rows = [...rows].sort((a, b) => b.id - a.id);
      else if (entity === "document") rows = [...rows].sort((a, b) => Number(b.is_master) - Number(a.is_master) || String(b.updated_at).localeCompare(String(a.updated_at)) || b.id - a.id);
      else rows = [...rows].sort((a, b) => Number(a.sort_order ?? 0) - Number(b.sort_order ?? 0) || a.id - b.id);
      return clone(rows) as never;
    },
    async get(entity, id) {
      return clone(find(entity, id)) as never;
    },
    async create(entity, data) {
      if (entity === "profile" || entity === "status_history") throw { code: "validation", message: t("Nicht erlaubt") };
      const row = insert(entity, data);
      save();
      return clone(row) as never;
    },
    async update(entity, id, data) {
      const row = find(entity, id);
      Object.assign(row, data, { updated_at: now() });
      if (entity === "task" && "done" in data) row.done_at = data.done ? now() : null;
      save();
      return clone(row) as never;
    },
    async remove(entity, id) {
      db.tables[entity] = tbl(entity).filter((r) => r.id !== id);
      if (entity === "document") {
        db.tables.document_version = tbl("document_version").filter((r) => r.document_id !== id);
        assets = assets.filter((a) => a.document_id !== id);
        for (const d of tbl("document")) if (d.parent_id === id) d.parent_id = null;
      }
      save();
    },
    async reorder(entity, ids) {
      ids.forEach((id, i) => (find(entity, id).sort_order = i));
      save();
    },
    async applicationOverview(includeArchived) {
      return tbl("application")
        .filter((a) => includeArchived || !a.archived)
        .sort((a, b) => Number(a.sort_order) - Number(b.sort_order) || a.id - b.id)
        .map(overviewRow) as ApplicationOverview[];
    },
    async applicationGet(id) {
      return overviewRow(find("application", id));
    },
    async applicationCreate(data) {
      const { status = "draft", ...rest } = data;
      if (!STATUS_ORDER.includes(status)) throw { code: "validation", message: t("Unbekannter Status") };
      const fields = pickAppFields(rest as Data);
      if (!fields.company_id) throw { code: "validation", message: t("Ungültige Eingabe: Unternehmen fehlt") };
      const row = insert("application", { ...fields, status, sort_order: nextOrder(status) });
      history(row.id, null, status, "Bewerbung angelegt");
      save();
      return overviewRow(row);
    },
    async applicationUpdate(id, data) {
      const row = find("application", id);
      Object.assign(row, pickAppFields(data as Data), { updated_at: now() });
      save();
      return overviewRow(row);
    },
    async applicationMove(id, status, orderedIds, note) {
      const row = find("application", id);
      if (row.status !== status) {
        const from = row.status as Status;
        row.status = status;
        history(id, from, status, note ?? "");
      }
      if (orderedIds.length) orderedIds.forEach((oid, i) => (find("application", oid).sort_order = i));
      else row.sort_order = nextOrder(status);
      save();
      return overviewRow(row);
    },
    async applicationsMoveMany(ids, status, note, on) {
      if (on) throw desktopOnly(t("Eigenes Datum für Statuswechsel"));
      for (const id of ids) await this.applicationMove(id, status, [], note);
      return [];
    },
    async applicationsRejectAfterInterview() {
      throw desktopOnly(t("Absage nach Gespräch"));
    },
    async statusHistorySetDate() {
      throw desktopOnly(t("Eigenes Datum für Statuswechsel"));
    },
    async applicationsUndoMoves() {
      throw desktopOnly(t("Rückgängig"));
    },
    async excelImportPreview() {
      throw desktopOnly(t("Excel-Import"));
    },
    async excelImportApply() {
      throw desktopOnly(t("Excel-Import"));
    },
    async applicationArchive(id, archived) {
      const row = find("application", id);
      row.archived = archived;
      save();
      return overviewRow(row);
    },
    async applicationDelete(id) {
      db.tables.application = tbl("application").filter((a) => a.id !== id);
      for (const n of ["task", "appointment", "note", "status_history"]) {
        db.tables[n] = tbl(n).filter((r) => r.application_id !== id);
      }
      for (const d of tbl("document")) if (d.application_id === id) d.application_id = null;
      save();
    },
    async settingsGetAll() {
      return clone(db.settings);
    },
    async settingsSet(key, value) {
      db.settings[key] = value;
      save();
    },
    async systemStats() {
      const mem = (performance as unknown as { memory?: { usedJSHeapSize: number } }).memory;
      return {
        total_memory: 0, used_memory: 0, available_memory: 0, cpu_usage: 0, cpu_count: navigator.hardwareConcurrency ?? 0,
        app_memory: mem?.usedJSHeapSize ?? 0, db_size: JSON.stringify(db).length, disk_free: null, disk_total: null,
      };
    },
    async ollamaStatus() {
      return { reachable: false, version: null, models: [], error: t("In der Browser-Vorschau nicht verfügbar") };
    },
    async environmentCheck() {
      return {
        items: [{ id: "preview", label: t("Browser-Vorschau"), status: "warn", detail: t("Umgebungsprüfung nur in der Desktop-App verfügbar."), required: false, help_url: null }],
        os: navigator.userAgent, app_version: "preview", data_dir: "localStorage", db_path: null, schema_version: 1,
      };
    },
    async appInfo() {
      return { version: "preview", data_dir: "localStorage", log_file: "", log: [], backups: [] };
    },
    async backupCreate() {
      throw { code: "internal", message: t("Backups sind nur in der Desktop-App verfügbar") };
    },
    // Dokumentdateien nur im Arbeitsspeicher (Vorschau)
    async documentAssets(documentId) {
      return assets.filter((a) => a.document_id === documentId).map(({ data: _d, ...info }) => info);
    },
    async documentAssetPut(documentId, name, data) {
      if (!/^[A-Za-z0-9 ._-]+(\/[A-Za-z0-9 ._-]+)*$/.test(name) || name.startsWith(".")) throw { code: "validation", message: t("Ungültiger Dateiname") };
      const mime = /\.png$/i.test(name) ? "image/png" : /\.jpe?g$/i.test(name) ? "image/jpeg" : "application/octet-stream";
      const existing = assets.find((a) => a.document_id === documentId && a.name === name);
      if (existing) Object.assign(existing, { data, size: data.length, mime });
      else assets.push({ id: ++db.seq, document_id: documentId, name, mime, size: data.length, data });
      const a = assets.find((x) => x.document_id === documentId && x.name === name)!;
      return { id: a.id, document_id: a.document_id, name: a.name, mime: a.mime, size: a.size };
    },
    async documentAssetGet(id) {
      const a = assets.find((x) => x.id === id);
      if (!a) throw { code: "not_found", message: t("Datei nicht gefunden") };
      return a.data.slice().buffer;
    },
    async documentAssetDelete(id) {
      assets = assets.filter((a) => a.id !== id);
    },
    async latexEngines() {
      return [];
    },
    async latexCompile() {
      throw { code: "validation", message: t("LaTeX-Kompilierung ist nur in der Desktop-App verfügbar") };
    },
    async latexCancel() {
      return false;
    },
    async latexPdf() {
      throw { code: "not_found", message: t("In der Browser-Vorschau gibt es kein kompiliertes PDF") };
    },
    async documentExportPdf() {
      throw { code: "validation", message: t("Export ist nur in der Desktop-App verfügbar") };
    },
    async documentExportLatex() {
      throw { code: "validation", message: t("Export ist nur in der Desktop-App verfügbar") };
    },
    async documentOpenTex() {
      throw { code: "validation", message: t("Dateiimport ist nur in der Desktop-App verfügbar") };
    },
    async documentImportZip() {
      throw { code: "validation", message: t("ZIP-Import ist nur in der Desktop-App verfügbar") };
    },
    // Job Discovery: Suchläufe, Abrufe und Importe nur in der Desktop-App (keine simulierten Treffer)
    async discoverySources() {
      return PREVIEW_SOURCES.map((s) => ({ ...s, note: t("Nur in der Desktop-App."), config: {}, enabled: true, last_status: "idle" as const, last_error: "", last_run_at: null }));
    },
    async discoverySourceSet() {
      throw desktopOnly(t("Quelleneinstellungen"));
    },
    async discoveryPortalConsent() {
      throw desktopOnly(t("Portalsuche"));
    },
    async discoveryRun() {
      throw desktopOnly(t("Suchläufe"));
    },
    async discoveryCancel() {},
    async discoveryStatus() {
      return { running: false, new_jobs: 0 };
    },
    async discoveryRuns() {
      return [];
    },
    async discoveryFeed() {
      return [];
    },
    async discoveryJob() {
      throw { code: "not_found", message: t("Stelle nicht gefunden") };
    },
    async discoveryRescore() {
      return 0;
    },
    async discoveryImport() {
      throw desktopOnly(t("Importe"));
    },
    async discoveryTakeOver() {
      throw desktopOnly(t("Die Übernahme"));
    },
    async browserStatus() {
      return { node: null, playwright: false, running: false, channel: "", dir: "", package: "" };
    },
    async browserSetup() {
      throw desktopOnly(t("Die Browser-Einrichtung"));
    },
    async browserOpen() {
      throw desktopOnly(t("Der assistierte Modus"));
    },
    async browserCapture() {
      throw desktopOnly(t("Der assistierte Modus"));
    },
    async browserClose() {},
    async openExternal(url) {
      window.open(url, "_blank", "noopener,noreferrer");
    },
    async onDiscovery() {
      return () => {};
    },
    // KI & Matching: Logik liegt ausschließlich in Rust – in der Vorschau keine simulierten Ergebnisse
    async aiStatus() {
      return {
        reachable: false, version: null, error: t("Nur in der Desktop-App"), models: [], configured_model: "", model: null, default_model: "qwen2.5:1.5b",
        mode: "balanced", modes: PREVIEW_MODES, paused: false, current: null, waiting: "", free_memory_mb: 0,
        queue: { queued: 0, running: 0, done: 0, error: 0, cancelled: 0, tokens_in: 0, tokens_out: 0, cost_eur: 0, cached: 0 },
        agents: [], budget: { limit_eur: 0, spent_eur: 0, note: "Nur lokale Modelle – Kosten 0 €." },
        providers: [{ key: "ollama", name: "Ollama (lokal)", enabled: true, cost: "0 €" }],
      };
    },
    async aiConfigure() {
      throw desktopOnly(t("KI-Einstellungen"));
    },
    async aiPause() {
      throw desktopOnly(t("KI-Einstellungen"));
    },
    async aiEnqueue() {
      throw desktopOnly(t("KI-Funktionen"));
    },
    async aiJobs() {
      return [];
    },
    async aiJob() {
      throw { code: "not_found", message: t("KI-Auftrag nicht gefunden") };
    },
    async aiCancel() {},
    async aiRetry() {},
    async aiClear() {
      return 0;
    },
    async onAi() {
      return () => {};
    },
    async matchWeights() {
      return [["domain", "Fachkompetenz", 30], ["experience", "Erfahrung", 25], ["technical", "Technik", 20], ["education", "Ausbildung", 10], ["soft", "Soft Skills", 10], ["other", "Sonstiges", 5]].map(
        ([key, label, weight]) => ({ key: key as string, label: label as string, weight: weight as number }),
      );
    },
    async matchWeightsSet() {
      throw desktopOnly(t("Matching-Einstellungen"));
    },
    async matchAnalyze() {
      throw desktopOnly(t("Matching-Analysen"));
    },
    async matchLatest() {
      return null;
    },
    async matchAi() {
      throw desktopOnly(t("KI-Funktionen"));
    },
    async cvDocxText() {
      throw desktopOnly(t("DOCX-Importe"));
    },
    async cvImportApply() {
      throw desktopOnly(t("Lebenslauf-Importe"));
    },
    async cvParseLatex() {
      throw desktopOnly(t("Lebenslauf-Importe"));
    },
    // Posteingang & Google: nur Desktop (Rust); Kalender zeigt lokale Termine der Vorschau
    async googleStatus() {
      return { client_configured: false, client_id_hint: null, keyring_available: false, connecting: false, mock: false, scopes: [], accounts: [] };
    },
    async googleSetClient() {
      throw desktopOnly(t("Google-Einstellungen"));
    },
    async googleClearClient() {},
    async googleConnect() {
      throw desktopOnly(t("Kontoverbindungen"));
    },
    async googleCancelConnect() {},
    async googleDisconnect() {},
    async imapStatus() {
      return { accounts: [], presets: [], mock: false, keyring_available: false };
    },
    async imapConnect() {
      throw desktopOnly(t("Kontoverbindungen"));
    },
    async imapDisconnect() {},
    // Workflow Center: Ausführung nur in der Desktop-App (Rust-Engine); die Vorschau zeigt den Bereich leer
    async workflowCatalog() {
      return { nodes: [], condition_fields: [], variables_help: "", max_nodes: 40, max_depth: 3, max_runs_per_hour: 30 };
    },
    async workflowList() {
      return [];
    },
    async workflowGet() {
      throw { code: "not_found", message: t("Workflow nicht gefunden") };
    },
    async workflowValidate() {
      return { ok: false, errors: [t("Prüfung nur in der Desktop-App")], warnings: [] };
    },
    async workflowSave() {
      throw desktopOnly(t("Workflows"));
    },
    async workflowSetEnabled() {
      throw desktopOnly(t("Workflows"));
    },
    async workflowDelete() {},
    async workflowDuplicate() {
      throw desktopOnly(t("Workflows"));
    },
    async workflowReset() {
      throw desktopOnly(t("Workflows"));
    },
    async workflowRun() {
      throw desktopOnly(t("Workflow-Läufe"));
    },
    async workflowRuns() {
      return [];
    },
    async workflowRunDetail() {
      throw { code: "not_found", message: t("Lauf nicht gefunden") };
    },
    async workflowCancel() {},
    async workflowDecide() {
      throw desktopOnly(t("Freigaben"));
    },
    async workflowApprovals() {
      return [];
    },
    async workflowStats() {
      return { enabled: 0, running: 0, waiting: 0, approvals: 0, errors_24h: 0 };
    },
    async workflowReportLatest() {
      return null;
    },
    async onWorkflow() {
      return () => {};
    },
    // Interview Center: Recherche, Generator und Simulator laufen in Rust – die Vorschau zeigt den Bereich leer
    async interviewOverview() {
      return [];
    },
    async researchRun() {
      throw desktopOnly(t("Recherchen"));
    },
    async researchLatest() {
      return null;
    },
    async researchNotes() {
      return [];
    },
    async researchNoteAdd() {
      throw desktopOnly(t("Eigene Quellen"));
    },
    async researchNoteDelete() {},
    async researchAi() {
      throw desktopOnly(t("KI-Zusammenfassungen"));
    },
    async interviewQuestions() {
      return [];
    },
    async interviewQuestionsGenerate() {
      throw desktopOnly(t("Interviewfragen"));
    },
    async interviewPrepGet() {
      throw desktopOnly(t("Selbstpräsentationen"));
    },
    async interviewPrepSave() {
      throw desktopOnly(t("Selbstpräsentationen"));
    },
    async sessionStart() {
      throw desktopOnly(t("Interview-Simulationen"));
    },
    async sessionAnswer() {
      throw desktopOnly(t("Interview-Simulationen"));
    },
    async sessionFinish() {
      throw desktopOnly(t("Interview-Simulationen"));
    },
    async sessionGet() {
      throw { code: "not_found", message: t("Sitzung nicht gefunden") };
    },
    async sessions() {
      return [];
    },
    async sessionDelete() {},
    async speechStatus() {
      return { available: false, binary: null, model: null, models: [], reason: t("Spracherkennung nur in der Desktop-App"), tools_dir: "", models_dir: "" };
    },
    async transcribe() {
      throw desktopOnly(t("Spracherkennungen"));
    },
    async analyticsReport() {
      throw desktopOnly(t("Auswertungen"));
    },
    async analyticsImpact() {
      throw desktopOnly(t("Auswertungen"));
    },
    async analyticsCosts() {
      throw desktopOnly(t("Auswertungen"));
    },
    async analyticsDashboard() {
      return { spent_month_eur: 0, budget_eur: 0, workflows_enabled: 0, workflow_runs_month: 0, saved_min_month: null, compared: 0, automation_rate_month: null, demo: false };
    },
    async activityTrack() {
      return false;
    },
    async activityClear() {
      return 0;
    },
    async impactSettingsSet() {
      throw desktopOnly(t("Impact-Einstellungen"));
    },
    async demoStatus() {
      return { enabled: false, seeded_at: null, demo_db_exists: false };
    },
    async demoSet() {
      throw desktopOnly(t("Demo-Modi"));
    },
    async coverLetterEnqueue() {
      throw desktopOnly(t("KI-Anschreiben"));
    },
    async documentCheck() {
      throw desktopOnly(t("Prüfungen"));
    },
    async qaEnqueue() {
      throw desktopOnly(t("KI-Funktionen"));
    },
    async qaLatest() {
      return null;
    },
    async analyticsAiEnqueue() {
      throw desktopOnly(t("KI-Funktionen"));
    },
    async analyticsAiLatest() {
      return null;
    },
    async coverLetterLatest() {
      return null;
    },
    // Bewerbungsmappe: PDF-Verarbeitung nur in Rust (Desktop)
    async attachmentList() {
      return [];
    },
    async attachmentAdd() {
      throw desktopOnly(t("Anlagen"));
    },
    async attachmentUpdate() {
      throw desktopOnly(t("Anlagen"));
    },
    async attachmentDelete() {
      throw desktopOnly(t("Anlagen"));
    },
    async attachmentPdf() {
      throw desktopOnly(t("Anlagen"));
    },
    async bundleList() {
      return [];
    },
    async bundleSuggest() {
      return [];
    },
    async bundleSave() {
      throw desktopOnly(t("Bewerbungsmappen"));
    },
    async bundleDelete() {
      throw desktopOnly(t("Bewerbungsmappen"));
    },
    async bundleBuild() {
      throw desktopOnly(t("Bewerbungsmappen"));
    },
    async bundlePdf() {
      throw desktopOnly(t("Bewerbungsmappen"));
    },
    async bundleExport() {
      throw desktopOnly(t("Bewerbungsmappen"));
    },
    async tailorPreview() {
      throw desktopOnly(t("Anpassungen an die Anzeige"));
    },
    async tailorApply() {
      throw desktopOnly(t("Anpassungen an die Anzeige"));
    },
    async tailorPrepare() {
      throw desktopOnly(t("Anpassungen an die Anzeige"));
    },
    async mailSync() {
      throw desktopOnly(t("E-Mail-Abgleiche"));
    },
    async mailImportText() {
      throw desktopOnly(t("E-Mail-Importe"));
    },
    async mailImportFiles() {
      throw desktopOnly(t("E-Mail-Importe"));
    },
    async inboxList() {
      return [];
    },
    async inboxCounts() {
      return { unread: 0, suggestions: 0 };
    },
    async inboxGet() {
      throw { code: "not_found", message: t("E-Mail nicht gefunden") };
    },
    async inboxUpdate() {
      throw desktopOnly(t("E-Mail-Funktionen"));
    },
    async inboxApplyStatus() {
      throw desktopOnly(t("E-Mail-Funktionen"));
    },
    async inboxCreateAppointment() {
      throw desktopOnly(t("E-Mail-Funktionen"));
    },
    async onInbox() {
      return () => {};
    },
    async draftTemplate() {
      throw desktopOnly(t("Antwortentwürfe"));
    },
    async draftsList() {
      return [];
    },
    async draftCreate() {
      throw desktopOnly(t("Antwortentwürfe"));
    },
    async draftUpdate() {
      throw desktopOnly(t("Antwortentwürfe"));
    },
    async draftApprove() {
      throw desktopOnly(t("Antwortentwürfe"));
    },
    async draftSend() {
      throw desktopOnly(t("Antwortentwürfe"));
    },
    async draftDelete() {},
    async draftMailto() {
      throw desktopOnly(t("Antwortentwürfe"));
    },
    async syncRuns() {
      return [];
    },
    async calendarEvents(from, to) {
      const rows = (db.tables.appointment ?? []) as unknown as { id: number; title: string; kind: string; starts_at: string; ends_at: string | null; location: string; application_id: number | null }[];
      return rows
        .filter((a) => a.starts_at < `${to}T00:00` && (a.ends_at ?? a.starts_at) >= `${from}T00:00`)
        .map((a) => ({ key: `a${a.id}`, entry: "appointment" as const, kind: a.kind, title: a.title, start: a.starts_at, end: a.ends_at, all_day: false, location: a.location, application_id: a.application_id, ref_id: a.id, source: "local", read_only: false, prep_minutes: null, reminder_minutes: null, done: false }))
        .sort((a, b) => a.start.localeCompare(b.start));
    },
    async calendarConflicts() {
      return [];
    },
    async calendarExportIcs() {
      throw desktopOnly(t("ICS-Exporte"));
    },
    async calendarImportIcs() {
      throw desktopOnly(t("ICS-Importe"));
    },
    async calendarImportIcsText() {
      throw desktopOnly(t("ICS-Importe"));
    },
    async googleCalendarSync() {
      throw desktopOnly(t("Kalender-Abgleiche"));
    },
  };
  // Zum Zurücksetzen in Tests
  (backend as unknown as { __reset: () => void }).__reset = () => {
    db = { seq: 0, tables: { profile: [{ ...PROFILE, id: 1, updated_at: now() } as Row] }, settings: {} };
    save();
  };
  return backend;
}

export type { StatusHistoryEntry };
