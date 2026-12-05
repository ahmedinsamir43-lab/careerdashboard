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
  const save = () => {
    try {
      globalThis.localStorage?.setItem(KEY, JSON.stringify(db));
    } catch {
      /* Speicher voll – Vorschau bleibt im RAM */
    }
  };
  const t = (name: string) => (db.tables[TABLE[name as EntityName] ?? name] ??= []);
  const find = (name: string, id: number) => {
    const row = t(name).find((r) => r.id === id);
    if (!row) throw { code: "not_found", message: `Nicht gefunden: ${name} #${id}` };
    return row;
  };
  const clone = <T>(v: T): T => JSON.parse(JSON.stringify(v)) as T;
  const insert = (name: string, data: Data): Row => {
    const row = { ...DEFAULTS[name], ...data, id: ++db.seq, created_at: now(), updated_at: now() } as Row;
    t(name).push(row);
    return row;
  };

  const ensureCompany = (name: string) => {
    const n = name.trim();
    if (!n) throw { code: "validation", message: "Ungültige Eingabe: Unternehmensname fehlt" };
    const c = t("company").find((r) => String(r.name).toLowerCase() === n.toLowerCase());
    return c ? c.id : insert("company", { name: n }).id;
  };

  const history = (id: number, from: Status | null, to: Status, note = "") => {
    insert("status_history", { application_id: id, from_status: from, to_status: to, changed_at: now(), source: "manual", note });
    const app = find("application", id);
    if (to !== "draft" && to !== "withdrawn" && !app.applied_on) app.applied_on = localDate();
  };

  const overviewRow = (a: Row): ApplicationDetail => {
    const nowLocal = new Date().toISOString().slice(0, 16);
    const tasks = t("task").filter((x) => x.application_id === a.id);
    const appts = t("appointment")
      .filter((x) => x.application_id === a.id && String(x.starts_at) >= nowLocal)
      .map((x) => String(x.starts_at))
      .sort();
    const hist = t("status_history").filter((h) => h.application_id === a.id);
    const company = t("company").find((c) => c.id === a.company_id);
    return clone({
      ...a,
      company_name: company?.name ?? "",
      has_job_description: Boolean(a.job_description),
      open_tasks: tasks.filter((x) => !x.done).length,
      total_tasks: tasks.length,
      notes_count: t("note").filter((n) => n.application_id === a.id).length,
      next_appointment: appts[0] ?? null,
      status_changed_at: hist.length ? String(hist[hist.length - 1].changed_at) : null,
    }) as unknown as ApplicationDetail;
  };

  const nextOrder = (status: string) =>
    Math.max(0, ...t("application").filter((a) => a.status === status && !a.archived).map((a) => Number(a.sort_order))) + 1;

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
      let rows = t(entity);
      if (filter) rows = rows.filter((r) => Object.entries(filter).every(([k, v]) => (r[k] ?? null) === v));
      if (entity === "status_history") rows = [...rows].sort((a, b) => String(a.changed_at).localeCompare(String(b.changed_at)));
      else if (entity === "appointment") rows = [...rows].sort((a, b) => String(a.starts_at).localeCompare(String(b.starts_at)));
      else if (entity === "note") rows = [...rows].sort((a, b) => b.id - a.id);
      else rows = [...rows].sort((a, b) => Number(a.sort_order ?? 0) - Number(b.sort_order ?? 0) || a.id - b.id);
      return clone(rows) as never;
    },
    async get(entity, id) {
      return clone(find(entity, id)) as never;
    },
    async create(entity, data) {
      if (entity === "profile" || entity === "status_history") throw { code: "validation", message: "Nicht erlaubt" };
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
      db.tables[entity] = t(entity).filter((r) => r.id !== id);
      save();
    },
    async reorder(entity, ids) {
      ids.forEach((id, i) => (find(entity, id).sort_order = i));
      save();
    },
    async applicationOverview(includeArchived) {
      return t("application")
        .filter((a) => includeArchived || !a.archived)
        .sort((a, b) => Number(a.sort_order) - Number(b.sort_order) || a.id - b.id)
        .map(overviewRow) as ApplicationOverview[];
    },
    async applicationGet(id) {
      return overviewRow(find("application", id));
    },
    async applicationCreate(data) {
      const { status = "draft", ...rest } = data;
      if (!STATUS_ORDER.includes(status)) throw { code: "validation", message: "Unbekannter Status" };
      const fields = pickAppFields(rest as Data);
      if (!fields.company_id) throw { code: "validation", message: "Ungültige Eingabe: Unternehmen fehlt" };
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
    async applicationArchive(id, archived) {
      const row = find("application", id);
      row.archived = archived;
      save();
      return overviewRow(row);
    },
    async applicationDelete(id) {
      db.tables.application = t("application").filter((a) => a.id !== id);
      for (const n of ["task", "appointment", "note", "status_history"]) {
        db.tables[n] = t(n).filter((r) => r.application_id !== id);
      }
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
      return { reachable: false, version: null, models: [], error: "In der Browser-Vorschau nicht verfügbar" };
    },
    async environmentCheck() {
      return {
        items: [{ id: "preview", label: "Browser-Vorschau", status: "warn", detail: "Umgebungsprüfung nur in der Desktop-App verfügbar.", required: false, help_url: null }],
        os: navigator.userAgent, app_version: "preview", data_dir: "localStorage", db_path: null, schema_version: 1,
      };
    },
    async backupCreate() {
      throw { code: "internal", message: "Backups sind nur in der Desktop-App verfügbar" };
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
