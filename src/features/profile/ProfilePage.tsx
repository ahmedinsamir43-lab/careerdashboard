import { Award, Briefcase, ChevronDown, ChevronUp, FileUp, FolderKanban, GraduationCap, Languages, Pencil, Plus, Trash2, UserRound, Wrench } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import type { EntityMap, Profile, Skill, SkillCategory } from "@/lib/types";
import { api } from "@/lib/api";
import { fmtDate } from "@/lib/domain/format";
import { useData } from "@/lib/useData";
import { mutate } from "@/store";
import { Topbar } from "@/components/layout";
import { CvImportDialog } from "@/features/ai/CvImport";
import { Badge, Button, Card, CardHeader, ConfirmDeleteButton, Dialog, EmptyState, Field, Input, Select, Spinner, Textarea, Tooltip, cn } from "@/components/ui";

// --------------------------------------------------------------------------- Feldschemata

type FieldType = "text" | "textarea" | "date" | "bool" | "select" | "number" | "url";
interface FieldDef {
  key: string;
  label: string;
  type?: FieldType;
  options?: [string, string][];
  span?: 1 | 2;
  required?: boolean;
  placeholder?: string;
  hint?: string;
  group?: string;
}

const LIBRARY_HINT = "Experience Library – Grundlage für stellenbezogene Lebensläufe. Nur echte Inhalte erfassen; KI formuliert später um, erfindet aber nichts hinzu.";

const EXPERIENCE_LIBRARY: FieldDef[] = [
  { key: "problem", label: "Problemstellung", type: "textarea", span: 2, group: LIBRARY_HINT, placeholder: "Welche Ausgangssituation / welches Problem lag vor?" },
  { key: "task", label: "Aufgabe", type: "textarea", span: 2, placeholder: "Wofür warst du verantwortlich?" },
  { key: "approach", label: "Vorgehensweise", type: "textarea", span: 2, placeholder: "Wie bist du vorgegangen?" },
  { key: "methods", label: "Methoden", placeholder: "z. B. Lean, BPMN, Scrum, Six Sigma" },
  { key: "technologies", label: "Technologien", placeholder: "z. B. SAP, Power BI, Python, SQL" },
  { key: "result", label: "Ergebnis", type: "textarea", span: 2 },
  { key: "impact", label: "Messbarer Nutzen", type: "textarea", span: 2, placeholder: "z. B. Durchlaufzeit −30 %, 4 h/Woche eingespart (nur belegbare Werte)" },
];

const SCHEMAS = {
  education: [
    { key: "institution", label: "Hochschule / Schule", required: true },
    { key: "degree", label: "Abschluss", placeholder: "B.Sc., M.Sc., Abitur …" },
    { key: "field", label: "Fachrichtung", placeholder: "Wirtschaftsingenieurwesen" },
    { key: "location", label: "Ort" },
    { key: "start_date", label: "Beginn", type: "date" },
    { key: "end_date", label: "Ende", type: "date" },
    { key: "current", label: "Laufend", type: "bool" },
    { key: "grade", label: "Note" },
    { key: "description", label: "Schwerpunkte / Abschlussarbeit", type: "textarea", span: 2 },
  ],
  experience: [
    { key: "title", label: "Position", required: true },
    { key: "company", label: "Unternehmen", required: true },
    { key: "location", label: "Ort" },
    { key: "employment_type", label: "Art", placeholder: "Vollzeit, Werkstudent, Praktikum …" },
    { key: "start_date", label: "Beginn", type: "date" },
    { key: "end_date", label: "Ende", type: "date" },
    { key: "current", label: "Aktuelle Position", type: "bool" },
    { key: "description", label: "Tätigkeiten (Stichpunkte, eine Zeile je Punkt)", type: "textarea", span: 2 },
    ...EXPERIENCE_LIBRARY,
  ],
  project: [
    { key: "name", label: "Projektname", required: true },
    { key: "role", label: "Rolle" },
    { key: "context", label: "Kontext", placeholder: "Studium, Unternehmen, privat …" },
    { key: "url", label: "Link", type: "url" },
    { key: "start_date", label: "Beginn", type: "date" },
    { key: "end_date", label: "Ende", type: "date" },
    ...EXPERIENCE_LIBRARY.filter((f) => f.key !== "task"),
  ],
  certificate: [
    { key: "name", label: "Zertifikat", required: true },
    { key: "issuer", label: "Aussteller" },
    { key: "issued_on", label: "Ausgestellt", type: "date" },
    { key: "expires_on", label: "Gültig bis", type: "date" },
    { key: "url", label: "Nachweis-Link", type: "url", span: 2 },
  ],
  skill: [
    { key: "name", label: "Skill", required: true },
    { key: "category", label: "Kategorie", type: "select", options: [["domain", "Fachkompetenz"], ["technical", "Technische Kenntnisse"], ["method", "Methoden"], ["soft", "Soft Skills"], ["other", "Sonstiges"]] },
    { key: "level", label: "Niveau (1–5)", type: "select", options: [["1", "1 – Grundlagen"], ["2", "2 – Anwendung mit Unterstützung"], ["3", "3 – Selbstständige Anwendung"], ["4", "4 – Fortgeschritten"], ["5", "5 – Experte"]] },
    { key: "years", label: "Erfahrung (Jahre)", type: "number" },
    { key: "keywords", label: "Synonyme / Keywords", span: 2, placeholder: "kommagetrennt, z. B. MS Excel, Tabellenkalkulation", hint: "Werden beim regelbasierten Matching mit Stellenanzeigen abgeglichen." },
  ],
  language: [
    { key: "language", label: "Sprache", required: true },
    { key: "level", label: "Niveau", type: "select", options: [["native", "Muttersprache"], ["C2", "C2"], ["C1", "C1"], ["B2", "B2"], ["B1", "B1"], ["A2", "A2"], ["A1", "A1"]] },
  ],
} satisfies Record<string, FieldDef[]>;

type ListEntity = keyof typeof SCHEMAS;

const NUMERIC_SELECT = new Set(["level:skill"]);

function emptyValues(entity: ListEntity): Record<string, unknown> {
  const v: Record<string, unknown> = {};
  for (const f of SCHEMAS[entity] as FieldDef[]) v[f.key] = f.type === "bool" ? false : f.type === "select" ? f.options![entity === "skill" && f.key === "level" ? 2 : 0][0] : "";
  return v;
}

function toPayload(entity: ListEntity, values: Record<string, unknown>) {
  const out: Record<string, unknown> = {};
  for (const f of SCHEMAS[entity] as FieldDef[]) {
    let v = values[f.key];
    if (f.type === "number") v = v === "" || v == null ? null : Number(String(v).replace(",", "."));
    else if (f.type === "date") v = v || null;
    else if (NUMERIC_SELECT.has(`${f.key}:${entity}`)) v = Number(v);
    else if (typeof v === "string") v = v.trim();
    out[f.key] = v;
  }
  return out;
}

function validate(entity: ListEntity, values: Record<string, unknown>) {
  const e: Record<string, string> = {};
  for (const f of SCHEMAS[entity] as FieldDef[]) {
    const v = values[f.key];
    if (f.required && !String(v ?? "").trim()) e[f.key] = "Pflichtfeld";
    if (f.type === "url" && v && !/^https?:\/\/\S+$/i.test(String(v))) e[f.key] = "Nur http(s)-Links";
    if (f.type === "number" && v !== "" && v != null && Number.isNaN(Number(String(v).replace(",", ".")))) e[f.key] = "Zahl erwartet";
  }
  const s = values.start_date as string, en = values.end_date as string;
  if (s && en && en < s) e.end_date = "Ende liegt vor Beginn";
  return e;
}

// --------------------------------------------------------------------------- Editor-Dialog

function ItemDialog({ entity, title, item, onClose }: { entity: ListEntity; title: string; item: Record<string, unknown> | "new" | null; onClose: () => void }) {
  const [values, setValues] = useState<Record<string, unknown>>({});
  const [errors, setErrors] = useState<Record<string, string>>({});
  useEffect(() => {
    if (item === "new") setValues(emptyValues(entity));
    else if (item) setValues(Object.fromEntries((SCHEMAS[entity] as FieldDef[]).map((f) => [f.key, item[f.key] == null ? "" : f.type === "select" ? String(item[f.key]) : item[f.key]])));
    setErrors({});
  }, [item, entity]);

  const save = async () => {
    const e = validate(entity, values);
    setErrors(e);
    if (Object.keys(e).length) return;
    const payload = toPayload(entity, values);
    const r = item === "new"
      ? await mutate(() => api.create(entity, payload), "Hinzugefügt")
      : await mutate(() => api.update(entity, (item as { id: number }).id, payload), "Gespeichert");
    if (r) onClose();
  };

  return (
    <Dialog open={item != null} onOpenChange={(o) => !o && onClose()} title={`${title} ${item === "new" ? "hinzufügen" : "bearbeiten"}`} className="w-[min(720px,94vw)]"
      footer={<><Button variant="ghost" onClick={onClose}>Abbrechen</Button><Button variant="primary" onClick={save}>Speichern</Button></>}>
      <form className="grid grid-cols-2 gap-x-4 gap-y-3.5" onSubmit={(e) => { e.preventDefault(); void save(); }}>
        {(SCHEMAS[entity] as FieldDef[]).map((f) => (
          <div key={f.key} className={cn(f.span === 2 && "col-span-2")}>
            {f.group && <p className="col-span-2 mt-2 mb-3 rounded-lg border border-ai/25 bg-ai/8 px-3 py-2 text-[0.75rem] text-ai">{f.group}</p>}
            {f.type === "bool" ? (
              <label className="flex h-full items-center gap-2 pt-5 text-[0.857rem]">
                <input type="checkbox" checked={Boolean(values[f.key])} onChange={(e) => setValues({ ...values, [f.key]: e.target.checked })} className="size-4 accent-[var(--c-primary)]" />
                {f.label}
              </label>
            ) : (
              <Field label={f.label + (f.required ? " *" : "")} hint={errors[f.key] ? <span className="text-danger">{errors[f.key]}</span> : f.hint}>
                {(id) => {
                  const common = { id, value: String(values[f.key] ?? ""), onChange: (e: { target: { value: string } }) => setValues({ ...values, [f.key]: e.target.value }), placeholder: f.placeholder };
                  if (f.type === "textarea") return <Textarea {...common} rows={3} />;
                  if (f.type === "select") return <Select {...common}>{f.options!.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</Select>;
                  return <Input {...common} type={f.type === "date" ? "date" : f.type === "url" ? "url" : "text"} inputMode={f.type === "number" ? "decimal" : undefined}
                    disabled={f.key === "end_date" && Boolean(values.current)} />;
                }}
              </Field>
            )}
          </div>
        ))}
        <button type="submit" className="hidden" />
      </form>
    </Dialog>
  );
}

// --------------------------------------------------------------------------- Listenabschnitt

function period(start: string | null, end: string | null, current?: boolean) {
  const f = (s: string | null) => (s ? fmtDate(s).slice(3) : "");
  if (!start && !end && !current) return "";
  return `${f(start) || "?"} – ${current ? "heute" : f(end) || "?"}`;
}

function Section<E extends ListEntity>({ entity, title, icon, render, emptyText }: {
  entity: E; title: string; icon: ReactNode; render: (item: EntityMap[E]) => ReactNode; emptyText: string;
}) {
  const { data: items } = useData(() => api.list(entity), [entity]);
  const [editing, setEditing] = useState<Record<string, unknown> | "new" | null>(null);
  const move = (idx: number, dir: -1 | 1) => {
    if (!items) return;
    const ids = items.map((i) => i.id);
    [ids[idx], ids[idx + dir]] = [ids[idx + dir], ids[idx]];
    void mutate(() => api.reorder(entity, ids));
  };
  return (
    <Card>
      <CardHeader title={title} icon={icon} subtitle={items ? `${items.length} Einträge` : undefined}
        action={<Button size="sm" onClick={() => setEditing("new")}><Plus className="size-3.5" /> Hinzufügen</Button>} />
      <div className="px-5 pb-4">
        {!items && <Spinner />}
        {items?.length === 0 && <p className="py-2 text-[0.857rem] text-subtle">{emptyText}</p>}
        <ul className="divide-y divide-line">
          {items?.map((item, idx) => (
            <li key={item.id} className="group flex items-start gap-3 py-3">
              <div className="min-w-0 flex-1">{render(item)}</div>
              <div className="flex shrink-0 items-center gap-0.5 opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100">
                <Button variant="ghost" size="icon" aria-label="Nach oben" disabled={idx === 0} onClick={() => move(idx, -1)}><ChevronUp className="size-4" /></Button>
                <Button variant="ghost" size="icon" aria-label="Nach unten" disabled={idx === items.length - 1} onClick={() => move(idx, 1)}><ChevronDown className="size-4" /></Button>
                <Button variant="ghost" size="icon" aria-label="Bearbeiten" onClick={() => setEditing(item as unknown as Record<string, unknown>)}><Pencil className="size-3.5" /></Button>
                <ConfirmDeleteButton onConfirm={() => void mutate(() => api.remove(entity, item.id), "Gelöscht")} />
              </div>
            </li>
          ))}
        </ul>
      </div>
      <ItemDialog entity={entity} title={title} item={editing} onClose={() => setEditing(null)} />
    </Card>
  );
}

function LibraryBadge({ item }: { item: { problem: string; approach: string; result: string; impact: string } }) {
  const filled = [item.problem, item.approach, item.result, item.impact].filter((x) => x.trim()).length;
  return (
    <Tooltip content="Ausgefüllte Experience-Library-Felder (Problem, Vorgehen, Ergebnis, Nutzen)">
      <Badge color={filled === 4 ? "#22C55E" : filled > 0 ? "#F59E0B" : undefined}>Library {filled}/4</Badge>
    </Tooltip>
  );
}

// --------------------------------------------------------------------------- Persönliche Daten

const PERSONAL: FieldDef[] = [
  { key: "first_name", label: "Vorname" }, { key: "last_name", label: "Nachname" },
  { key: "headline", label: "Berufliche Kurzbezeichnung", span: 2, placeholder: "z. B. Wirtschaftsingenieur (M.Sc.) – Digitalisierung & Prozessoptimierung" },
  { key: "email", label: "E-Mail" }, { key: "phone", label: "Telefon" },
  { key: "street", label: "Straße" }, { key: "postal_code", label: "PLZ" }, { key: "city", label: "Ort" }, { key: "country", label: "Land" },
  { key: "birth_date", label: "Geburtsdatum (optional)", type: "date" }, { key: "website", label: "Website", type: "url" },
  { key: "linkedin", label: "LinkedIn", type: "url" }, { key: "github", label: "GitHub", type: "url" },
  { key: "summary", label: "Profil / Kurzprofil", type: "textarea", span: 2 },
  { key: "career_goals", label: "Berufliche Ziele", type: "textarea", span: 2 },
  { key: "interests", label: "Interessen", span: 2 },
  { key: "salary_min", label: "Gehaltsvorstellung min. (€/Jahr)", type: "number" }, { key: "salary_max", label: "Gehaltsvorstellung max. (€/Jahr)", type: "number" },
  { key: "preferred_regions", label: "Bevorzugte Regionen", placeholder: "z. B. OWL, Hamburg, remote" },
  { key: "remote_preference", label: "Arbeitsmodell", type: "select", options: [["any", "Egal"], ["onsite", "Vor Ort"], ["hybrid", "Hybrid"], ["remote", "Remote"]] },
];

function PersonalCard() {
  const { data: profile } = useData(() => api.get("profile", 1));
  const [values, setValues] = useState<Record<string, string>>({});
  const [errors, setErrors] = useState<Record<string, string>>({});
  const toValues = (p: Profile) => Object.fromEntries(PERSONAL.map((f) => [f.key, p[f.key as keyof Profile] == null ? "" : String(p[f.key as keyof Profile])]));
  useEffect(() => { if (profile) setValues(toValues(profile)); }, [profile]);
  if (!profile) return <Card className="p-6"><Spinner /></Card>;
  const dirty = JSON.stringify(values) !== JSON.stringify(toValues(profile));

  const save = async () => {
    const e: Record<string, string> = {};
    for (const f of PERSONAL) {
      const v = values[f.key];
      if (f.type === "url" && v && !/^https?:\/\/\S+$/i.test(v)) e[f.key] = "Nur http(s)-Links";
      if (f.type === "number" && v && !/^\d+$/.test(v.replace(/[.\s]/g, ""))) e[f.key] = "Ganze Zahl erwartet";
    }
    if (values.email && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(values.email)) e.email = "Ungültige E-Mail";
    setErrors(e);
    if (Object.keys(e).length) return;
    const payload: Record<string, unknown> = {};
    for (const f of PERSONAL) {
      const v = values[f.key].trim();
      payload[f.key] = f.type === "number" ? (v ? Number(v.replace(/[.\s]/g, "")) : null) : f.type === "date" ? v || null : v;
    }
    await mutate(() => api.update("profile", 1, payload), "Profil gespeichert");
  };

  const name = `${values.first_name ?? ""} ${values.last_name ?? ""}`.trim();
  return (
    <Card>
      <div className="flex items-center gap-4 border-b border-line px-5 py-4">
        <div className="grid size-14 place-items-center rounded-2xl bg-gradient-to-br from-primary to-ai text-[1.286rem] font-semibold text-white">
          {name ? name.split(" ").map((w) => w[0]).slice(0, 2).join("").toUpperCase() : <UserRound className="size-6" />}
        </div>
        <div className="min-w-0 flex-1">
          <h2 className="truncate text-[1.143rem] font-semibold">{name || "Dein Name"}</h2>
          <p className="truncate text-[0.857rem] text-muted">{values.headline || "Berufliche Kurzbezeichnung ergänzen"}</p>
        </div>
        <p className="text-[0.75rem] text-subtle">Zuletzt gespeichert: {fmtDate(profile.updated_at)}</p>
      </div>
      <form className="grid grid-cols-2 gap-x-4 gap-y-3.5 p-5" onSubmit={(e) => { e.preventDefault(); void save(); }}>
        {PERSONAL.map((f) => (
          <Field key={f.key} label={f.label} className={cn(f.span === 2 && "col-span-2")} hint={errors[f.key] && <span className="text-danger">{errors[f.key]}</span>}>
            {(id) => {
              const common = { id, value: values[f.key] ?? "", onChange: (e: { target: { value: string } }) => setValues({ ...values, [f.key]: e.target.value }), placeholder: f.placeholder };
              if (f.type === "textarea") return <Textarea {...common} rows={3} />;
              if (f.type === "select") return <Select {...common}>{f.options!.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</Select>;
              return <Input {...common} type={f.type === "date" ? "date" : "text"} inputMode={f.type === "number" ? "numeric" : undefined} />;
            }}
          </Field>
        ))}
        <div className="col-span-2 flex items-center justify-end gap-2">
          {dirty && <span className="mr-auto text-[0.786rem] text-warning">Ungespeicherte Änderungen</span>}
          <Button variant="ghost" disabled={!dirty} onClick={() => setValues(toValues(profile))}>Verwerfen</Button>
          <Button type="submit" variant="primary" disabled={!dirty}>Speichern</Button>
        </div>
      </form>
    </Card>
  );
}

// --------------------------------------------------------------------------- Skills

const CATEGORY_LABELS: Record<SkillCategory, string> = { domain: "Fachkompetenz", technical: "Technische Kenntnisse", method: "Methoden", soft: "Soft Skills", other: "Sonstiges" };

function SkillsCard() {
  const { data: skills } = useData(() => api.list("skill"));
  const [editing, setEditing] = useState<Record<string, unknown> | "new" | null>(null);
  const groups = (Object.keys(CATEGORY_LABELS) as SkillCategory[]).map((c) => [c, skills?.filter((s) => s.category === c) ?? []] as const);
  return (
    <Card>
      <CardHeader title="Skills" icon={<Wrench className="size-4" />} subtitle="Grundlage für das regelbasierte Profil-Matching"
        action={<Button size="sm" onClick={() => setEditing("new")}><Plus className="size-3.5" /> Hinzufügen</Button>} />
      <div className="space-y-4 px-5 pb-5">
        {skills?.length === 0 && <p className="text-[0.857rem] text-subtle">Noch keine Skills erfasst.</p>}
        {groups.filter(([, list]) => list.length).map(([cat, list]) => (
          <div key={cat}>
            <h4 className="mb-2 text-[0.75rem] font-medium tracking-wide text-subtle uppercase">{CATEGORY_LABELS[cat]}</h4>
            <div className="flex flex-wrap gap-2">
              {list.map((s: Skill) => (
                <button key={s.id} type="button" onClick={() => setEditing(s as unknown as Record<string, unknown>)}
                  className="group flex items-center gap-2 rounded-lg border border-line bg-bg/40 px-2.5 py-1.5 text-[0.857rem] hover:border-line-strong" title={s.keywords ? `Keywords: ${s.keywords}` : undefined}>
                  {s.name}
                  <span className="flex gap-0.5" aria-label={`Niveau ${s.level} von 5`}>
                    {[1, 2, 3, 4, 5].map((n) => <span key={n} className={cn("size-1.5 rounded-full", n <= s.level ? "bg-primary" : "bg-line-strong")} />)}
                  </span>
                  <span role="button" tabIndex={0} aria-label={`${s.name} löschen`} className="hidden text-subtle group-hover:inline hover:text-danger"
                    onClick={(e) => { e.stopPropagation(); void mutate(() => api.remove("skill", s.id)); }}>
                    <Trash2 className="size-3" />
                  </span>
                </button>
              ))}
            </div>
          </div>
        ))}
      </div>
      <ItemDialog entity="skill" title="Skill" item={editing} onClose={() => setEditing(null)} />
    </Card>
  );
}

// --------------------------------------------------------------------------- Seite

const LANGUAGE_LABEL: Record<string, string> = { native: "Muttersprache" };

export function ProfilePage() {
  const [importOpen, setImportOpen] = useState(false);
  return (
    <div className="flex h-full flex-col">
      <Topbar title="My Profile" subtitle="Master-Profil – zentrale, wahrheitsgetreue Datenbasis für Matching und Dokumente"
        actions={<Button size="sm" onClick={() => setImportOpen(true)}><FileUp className="size-4" />Lebenslauf importieren</Button>} />
      <CvImportDialog open={importOpen} onClose={() => setImportOpen(false)} />
      <div className="min-h-0 flex-1 overflow-y-auto px-7 py-6">
        <div className="mx-auto grid max-w-[1400px] grid-cols-1 gap-4 xl:grid-cols-[minmax(0,1.1fr)_minmax(0,1fr)]">
          <div className="space-y-4">
            <PersonalCard />
            <Section entity="experience" title="Berufserfahrung" icon={<Briefcase className="size-4" />} emptyText="Noch keine Stationen erfasst."
              render={(e) => (
                <div>
                  <div className="flex flex-wrap items-center gap-2">
                    <p className="font-medium">{e.title}</p>
                    <LibraryBadge item={e} />
                  </div>
                  <p className="text-[0.857rem] text-muted">{e.company}{e.location && ` · ${e.location}`}{e.employment_type && ` · ${e.employment_type}`}</p>
                  <p className="text-[0.75rem] text-subtle">{period(e.start_date, e.end_date, e.current)}</p>
                  {e.technologies && <p className="mt-1 truncate text-[0.75rem] text-subtle">Technologien: {e.technologies}</p>}
                </div>
              )} />
            <Section entity="project" title="Projekte" icon={<FolderKanban className="size-4" />} emptyText="Noch keine Projekte erfasst."
              render={(p) => (
                <div>
                  <div className="flex flex-wrap items-center gap-2"><p className="font-medium">{p.name}</p><LibraryBadge item={p} /></div>
                  <p className="text-[0.857rem] text-muted">{[p.role, p.context].filter(Boolean).join(" · ")}</p>
                  <p className="text-[0.75rem] text-subtle">{period(p.start_date, p.end_date)}</p>
                </div>
              )} />
          </div>
          <div className="space-y-4">
            <Section entity="education" title="Ausbildung" icon={<GraduationCap className="size-4" />} emptyText="Noch keine Ausbildung erfasst."
              render={(e) => (
                <div>
                  <p className="font-medium">{[e.degree, e.field].filter(Boolean).join(" ") || e.institution}</p>
                  <p className="text-[0.857rem] text-muted">{e.institution}{e.location && ` · ${e.location}`}{e.grade && ` · Note ${e.grade}`}</p>
                  <p className="text-[0.75rem] text-subtle">{period(e.start_date, e.end_date, e.current)}</p>
                </div>
              )} />
            <SkillsCard />
            <Section entity="language" title="Sprachen" icon={<Languages className="size-4" />} emptyText="Noch keine Sprachen erfasst."
              render={(l) => <p><span className="font-medium">{l.language}</span> <span className="text-muted">· {LANGUAGE_LABEL[l.level] ?? l.level}</span></p>} />
            <Section entity="certificate" title="Zertifikate" icon={<Award className="size-4" />} emptyText="Noch keine Zertifikate erfasst."
              render={(c) => (
                <div>
                  <p className="font-medium">{c.name}</p>
                  <p className="text-[0.857rem] text-muted">{c.issuer}{c.issued_on && ` · ${fmtDate(c.issued_on)}`}</p>
                </div>
              )} />
            <Card className="p-5">
              <EmptyState title="Lebenslauf-Import (PDF, DOCX, LaTeX)">
                Der Import bestehender Lebensläufe wird mit dem Document Studio (Phase 2) und der KI-Extraktion (Phase 3) umgesetzt. Bis dahin werden Daten hier manuell gepflegt.
              </EmptyState>
            </Card>
          </div>
        </div>
      </div>
    </div>
  );
}
