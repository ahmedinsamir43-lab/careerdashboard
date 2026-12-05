import {
  BadgeCheck, Ban, Briefcase, Building2, Compass, ExternalLink, FileText, Globe, Import, MapPin, Pencil, Play, Plus, RefreshCw,
  Search, Star, StarOff, TriangleAlert,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { api, errorMessage } from "@/lib/api";
import { fmtDate, fmtDateTime, relativeDays } from "@/lib/domain/format";
import { REMOTE_LABELS } from "@/lib/domain/status";
import type { JobDetail, JobRow, JobSource, SearchProfile, WatchEntry } from "@/lib/types";
import { useData } from "@/lib/useData";
import { mutate, useApp } from "@/store";
import {
  Badge, Button, Card, CardHeader, ConfirmDeleteButton, Dialog, Drawer, EmptyState, Field, Input, Menu, MenuContent, MenuItem, MenuTrigger,
  LabeledSwitch, Select, Spinner, Switch, Tabs, Textarea, cn,
} from "@/components/ui";
import { copyForApplication } from "@/features/documents/DocumentsPage";
import { useMonitor } from "./monitor";
import { ImportDialog, AssistDialog } from "./ImportDialogs";
import { SETTING_SHOW_ALERT_IMPORT } from "@/features/inbox/sync";
import { deriveTitles, parseList, splitInput } from "./titles";

type Tab = "feed" | "profiles" | "watchlist" | "sources";

export const SOURCE_SHORT: Record<string, string> = {
  ba: "Arbeitsagentur", watchlist: "Karriereseite", rss: "Feed", mail: "Job-Alert", indeed: "Indeed", stepstone: "StepStone",
  linkedin: "LinkedIn", xing: "XING", stellenanzeigen: "stellenanzeigen.de", mcp: "MCP", manual: "Manuell",
};

export function scoreColor(s: number | null | undefined) {
  if (s == null) return "var(--c-subtle)";
  return s >= 75 ? "var(--c-success)" : s >= 50 ? "var(--c-warning)" : "var(--c-muted)";
}

export function DiscoveryPage() {
  const [tab, setTab] = useState<Tab>("feed");
  const [importOpen, setImportOpen] = useState(false);
  const [assistOpen, setAssistOpen] = useState(false);
  const running = useMonitor((s) => s.running);
  const profiles = useData(() => api.list("search_profile"), []);
  const navigate = useApp((s) => s.navigate);

  const run = async (id: number) => {
    await mutate(() => api.discoveryRun(id));
    useMonitor.setState({ running: true });
  };

  return (
    <div className="flex h-full flex-col">
      <header className="flex flex-wrap items-center gap-3 border-b border-line px-7 pt-6 pb-4">
        <div className="mr-auto min-w-0">
          <h1 className="text-[1.5rem] font-semibold tracking-tight">Job Discovery</h1>
          <p className="text-[0.857rem] text-muted">Stellen aus zulässigen Quellen sammeln, bewerten und übernehmen – ohne automatische Bewerbung.</p>
        </div>
        <div className="flex shrink-0 items-center gap-2">
        <Button variant="ghost" size="sm" onClick={() => navigate("workflows")}>Suchmonitor</Button>
        <Button size="sm" onClick={() => setAssistOpen(true)}><Globe className="size-4" />Assistiert suchen</Button>
        <Button size="sm" onClick={() => setImportOpen(true)}><Import className="size-4" />Importieren</Button>
        <Menu>
          <MenuTrigger asChild>
            <Button variant="primary" size="sm" disabled={running}>
              {running ? <Spinner className="text-white" /> : <Play className="size-4" />}
              {running ? "Suche läuft …" : "Suchlauf starten"}
            </Button>
          </MenuTrigger>
          <MenuContent>
            {(profiles.data ?? []).filter((p) => p.enabled).map((p) => (
              <MenuItem key={p.id} onSelect={() => void run(p.id)}>{p.name}</MenuItem>
            ))}
            {!profiles.data?.length && <MenuItem disabled>Zuerst ein Suchprofil anlegen</MenuItem>}
          </MenuContent>
        </Menu>
        </div>
      </header>
      <div className="px-7 pt-3">
        <Tabs<Tab>
          value={tab}
          onChange={setTab}
          items={[
            { id: "feed", label: "Feed" },
            { id: "profiles", label: "Suchprofile" },
            { id: "watchlist", label: "Watchlist" },
            { id: "sources", label: "Quellen" },
          ]}
        />
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-7 py-4">
        {tab === "feed" && <FeedView profiles={profiles.data ?? []} />}
        {tab === "profiles" && <ProfilesView profiles={profiles.data ?? []} onRun={run} running={running} />}
        {tab === "watchlist" && <WatchlistView />}
        {tab === "sources" && <SourcesView />}
      </div>
      <ImportDialog open={importOpen} onOpenChange={setImportOpen} profiles={profiles.data ?? []} />
      <AssistDialog open={assistOpen} onOpenChange={setAssistOpen} profiles={profiles.data ?? []} />
    </div>
  );
}

// --------------------------------------------------------------------------- Feed

function FeedView({ profiles }: { profiles: SearchProfile[] }) {
  const [state, setState] = useState<string>("active");
  const [minScore, setMinScore] = useState<string>("");
  const [source, setSource] = useState("");
  const [remote, setRemote] = useState("");
  const [q, setQ] = useState("");
  const [profileId, setProfileId] = useState("");
  const [openId, setOpenId] = useState<number | null>(null);
  const feed = useData(
    () =>
      api.discoveryFeed({
        state: state as never,
        min_score: minScore ? Number(minScore) : null,
        source,
        remote,
        q,
        profile_id: profileId ? Number(profileId) : null,
      }),
    [state, minScore, source, remote, q, profileId],
  );
  const jobs = feed.data ?? [];

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center gap-2">
        <div className="relative w-64">
          <Search className="pointer-events-none absolute top-2.5 left-2.5 size-4 text-subtle" />
          <Input aria-label="Stellen durchsuchen" placeholder="Titel, Unternehmen, Ort" className="pl-8" value={q} onChange={(e) => setQ(e.target.value)} />
        </div>
        <Select aria-label="Status" value={state} onChange={(e) => setState(e.target.value)} className="w-40">
          <option value="active">Aktiv</option>
          <option value="new">Neu</option>
          <option value="favorite">Favoriten</option>
          <option value="dismissed">Ausgeblendet</option>
          <option value="applied">Beworben</option>
          <option value="expired">Abgelaufen</option>
          <option value="all">Alle</option>
        </Select>
        <Select aria-label="Mindestscore" value={minScore} onChange={(e) => setMinScore(e.target.value)} className="w-36">
          <option value="">Jeder Score</option>
          <option value="50">ab 50</option>
          <option value="70">ab 70</option>
          <option value="85">ab 85</option>
        </Select>
        <Select aria-label="Quelle" value={source} onChange={(e) => setSource(e.target.value)} className="w-40">
          <option value="">Alle Quellen</option>
          {Object.entries(SOURCE_SHORT).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
        </Select>
        <Select aria-label="Arbeitsort" value={remote} onChange={(e) => setRemote(e.target.value)} className="w-32">
          <option value="">Jeder Ort</option>
          <option value="remote">Remote</option>
          <option value="hybrid">Hybrid</option>
          <option value="onsite">Vor Ort</option>
        </Select>
        <Select aria-label="Suchprofil" value={profileId} onChange={(e) => setProfileId(e.target.value)} className="w-44">
          <option value="">Alle Suchprofile</option>
          {profiles.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
        </Select>
        <span className="ml-auto text-[0.786rem] text-muted">{jobs.length} Stellen</span>
        <Button variant="ghost" size="sm" onClick={() => void mutate(() => api.discoveryRescore(), "Scores neu berechnet")} title="Nach Profiländerungen neu bewerten">
          <RefreshCw className="size-4" />Neu bewerten
        </Button>
      </div>
      {feed.loading && !feed.data ? (
        <div className="grid place-items-center py-16"><Spinner /></div>
      ) : feed.error ? (
        <p className="text-danger">{feed.error}</p>
      ) : jobs.length === 0 ? (
        <Card>
          <EmptyState icon={<Compass className="size-6" />} title="Keine Stellen">
            Lege ein Suchprofil an und starte einen Suchlauf, oder importiere MCP-Ergebnisse oder einzelne Anzeigen.
            {api.kind === "preview" && " In der Browser-Vorschau gibt es keine Suche und keine Beispieltreffer."}
          </EmptyState>
        </Card>
      ) : (
        <div className="space-y-2" data-testid="job-feed">
          {jobs.map((j) => <JobCard key={j.id} job={j} onOpen={() => setOpenId(j.id)} />)}
        </div>
      )}
      <JobDrawer id={openId} onClose={() => { setOpenId(null); useApp.getState().invalidate(); }} />
    </div>
  );
}

function alsoOn(job: JobRow): { source: string; url: string }[] {
  return (job.also_on ?? "")
    .split("\n")
    .filter(Boolean)
    .map((l) => {
      const [source, ...rest] = l.split("|");
      return { source, url: rest.join("|") };
    });
}

function JobCard({ job, onOpen }: { job: JobRow; onOpen: () => void }) {
  const others = alsoOn(job);
  const setState = (state: string) => void mutate(() => api.update("job", job.id, { state }));
  const gaps = job.score_details?.gaps ?? [];
  return (
    <Card className={cn("flex items-center gap-4 px-4 py-3 transition-colors hover:border-line-strong", job.state === "new" && "border-l-2 border-l-primary")}>
      <div
        className="grid size-12 shrink-0 place-items-center rounded-xl text-[1rem] font-semibold tabular-nums"
        style={{ background: `color-mix(in srgb, ${scoreColor(job.score)} 14%, transparent)`, color: scoreColor(job.score) }}
        title={job.score == null ? "Nicht bewertbar (zu wenige Angaben)" : "Regelbasierter Match-Score"}>
        {job.score == null ? "–" : Math.round(job.score)}
      </div>
      <button type="button" onClick={onOpen} className="min-w-0 flex-1 text-left">
        <div className="flex items-center gap-2">
          <span className="truncate font-medium">{job.title}</span>
          {job.state === "new" && <Badge color="var(--c-primary)">Neu</Badge>}
          {job.application_id && <Badge color="var(--c-success)">In Bewerbungen</Badge>}
          {job.state === "applied" && !job.application_id && <Badge color="var(--c-success)">Bereits beworben</Badge>}
          {job.state === "expired" && <Badge color="var(--c-danger)">Abgelaufen</Badge>}
          {job.completeness === "partial" && <Badge title="Nur Teildaten (z. B. aus Job-Alert) – Beschreibung über den Originallink">Teildaten</Badge>}
        </div>
        <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-[0.786rem] text-muted">
          {job.company && <span className="flex items-center gap-1"><Building2 className="size-3.5" />{job.company}</span>}
          {job.location && <span className="flex items-center gap-1"><MapPin className="size-3.5" />{job.location}</span>}
          {job.remote_type && <span>{REMOTE_LABELS[job.remote_type]}</span>}
          {job.salary_text && <span>{job.salary_text}</span>}
          <span>{job.published_at ? `veröffentlicht ${fmtDate(job.published_at)}` : `gefunden ${relativeDays(job.first_seen_at)}`}</span>
          <span className="flex items-center gap-1">
            <Badge>{SOURCE_SHORT[job.source] ?? job.source}</Badge>
            {others.map((o) => <Badge key={o.source + o.url} title="Dublette aus weiterer Quelle">auch {SOURCE_SHORT[o.source] ?? o.source}</Badge>)}
          </span>
          {gaps.length > 0 && <span className="text-warning">Lücken: {gaps.slice(0, 3).join(", ")}{gaps.length > 3 ? " …" : ""}</span>}
        </div>
      </button>
      <div className="flex shrink-0 items-center gap-1">
        <Button variant="ghost" size="icon" aria-label={job.state === "favorite" ? "Favorit entfernen" : "Als Favorit merken"} onClick={() => setState(job.state === "favorite" ? "seen" : "favorite")}>
          {job.state === "favorite" ? <Star className="size-4 fill-current text-warning" /> : <Star className="size-4" />}
        </Button>
        {job.state !== "dismissed" ? (
          <Button variant="ghost" size="icon" aria-label="Ausblenden" onClick={() => setState("dismissed")}><Ban className="size-4" /></Button>
        ) : (
          <Button variant="ghost" size="icon" aria-label="Wieder einblenden" onClick={() => setState("seen")}><StarOff className="size-4" /></Button>
        )}
        {job.url && (
          <Button variant="ghost" size="icon" aria-label="Originalanzeige öffnen" onClick={() => void mutate(() => api.openExternal(job.url))}><ExternalLink className="size-4" /></Button>
        )}
      </div>
    </Card>
  );
}

function JobDrawer({ id, onClose }: { id: number | null; onClose: () => void }) {
  const [job, setJob] = useState<JobDetail | null>(null);
  const [company, setCompany] = useState("");
  const [busy, setBusy] = useState(false);
  const { openDetail, openDocument, toast, invalidate } = useApp.getState();
  useEffect(() => {
    setJob(null);
    if (id == null) return;
    api.discoveryJob(id).then((j) => {
      setJob(j);
      setCompany(j.company);
    }).catch((e) => toast("error", errorMessage(e)));
  }, [id, toast]);

  const takeOver = async (withDocs: boolean) => {
    if (!job) return;
    setBusy(true);
    try {
      const r = await api.discoveryTakeOver(job.id, company);
      invalidate();
      if (withDocs) {
        const masters = (await api.list("document")).filter((d) => d.is_master && (d.kind === "cv" || d.kind === "cover_letter"));
        if (!masters.length) {
          toast("info", "Bewerbungsentwurf angelegt. Keine Master-Dokumente vorhanden – im Document Studio anlegen.");
          openDetail(r.application_id);
        } else {
          const app = (await api.applicationOverview(false)).find((a) => a.id === r.application_id);
          let first: number | null = null;
          for (const m of masters) {
            if (app) {
              const d = await copyForApplication(m, app);
              first ??= d.id;
            }
          }
          toast("success", `Bewerbungsentwurf mit ${masters.length} Dokument(en) angelegt – nichts wurde versendet`);
          if (first != null) openDocument(first);
        }
      } else {
        toast("success", r.existing ? "Bewerbung existiert bereits" : "Als Bewerbungsentwurf übernommen");
        openDetail(r.application_id);
      }
      onClose();
    } catch (e) {
      toast("error", errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const d = job?.score_details;
  return (
    <Drawer open={id != null} onOpenChange={(o) => !o && onClose()} title="Stellendetails">
      {!job ? (
        <div className="grid h-full place-items-center"><Spinner /></div>
      ) : (
        <div className="space-y-5 p-6" data-testid="job-detail">
          <div className="flex items-start gap-4">
            <div className="grid size-14 shrink-0 place-items-center rounded-2xl text-[1.2rem] font-semibold"
              style={{ background: `color-mix(in srgb, ${scoreColor(job.score)} 14%, transparent)`, color: scoreColor(job.score) }}>
              {job.score == null ? "–" : Math.round(job.score)}
            </div>
            <div className="min-w-0">
              <h2 className="text-[1.25rem] font-semibold">{job.title}</h2>
              <p className="text-muted">{[job.company, job.location, job.remote_type && REMOTE_LABELS[job.remote_type]].filter(Boolean).join(" · ")}</p>
              <p className="mt-1 text-[0.786rem] text-subtle">
                {SOURCE_SHORT[job.source] ?? job.source} · zuerst gesehen {fmtDateTime(job.first_seen_at)}
                {job.published_at && ` · veröffentlicht ${fmtDate(job.published_at)}`}
                {job.valid_through && ` · gültig bis ${fmtDate(job.valid_through)}`}
              </p>
            </div>
          </div>

          <Card className="p-4">
            <div className="mb-2 flex items-center justify-between">
              <h3 className="font-semibold">Score-Erklärung</h3>
              <span className="text-[0.714rem] text-subtle">Methode: {d?.method ?? "regelbasiert"} · nur bewertbare Kriterien zählen</span>
            </div>
            <div className="space-y-1.5">
              {(d?.components ?? []).map((c) => (
                <div key={c.key} className="flex items-center gap-3 text-[0.857rem]">
                  <span className="w-28 shrink-0 text-muted">{c.label}</span>
                  <span className="w-16 shrink-0 tabular-nums">{c.evaluated ? `${c.points}/${c.max}` : "–"}</span>
                  <span className={cn("min-w-0 flex-1", !c.evaluated && "text-subtle")}>{c.evaluated ? c.reason : `nicht bewertet: ${c.reason}`}</span>
                </div>
              ))}
            </div>
            <div className="mt-3 flex flex-wrap gap-1.5">
              {(d?.matched_skills ?? []).map((s) => <Badge key={s} color="var(--c-success)">{s}</Badge>)}
              {(d?.gaps ?? []).map((s) => <Badge key={s} color="var(--c-warning)" title="In der Anzeige gefordert, nicht im Profil">Lücke: {s}</Badge>)}
            </div>
            <p className="mt-2 text-[0.714rem] text-subtle">Regelbasierter Feed-Score. KI-Einschätzung (lokal) nach Übernahme als Bewerbung im Reiter „Matching“.</p>
          </Card>

          {job.completeness === "partial" && (
            <p className="flex items-center gap-2 rounded-lg bg-warning/10 px-3 py-2 text-[0.857rem] text-warning">
              <TriangleAlert className="size-4 shrink-0" />Nur Teildaten. Details stehen in der Originalanzeige; Skills wurden nicht bewertet.
            </p>
          )}
          {job.tasks && <Section title="Aufgaben" text={job.tasks} />}
          {job.requirements && <Section title="Anforderungen" text={job.requirements} />}
          {job.description && !job.tasks && !job.requirements && <Section title="Beschreibung" text={job.description} />}
          {job.description && (job.tasks || job.requirements) && (
            <details>
              <summary className="cursor-pointer text-[0.857rem] text-muted">Vollständige Beschreibung</summary>
              <pre className="mt-2 font-sans text-[0.857rem] whitespace-pre-wrap">{job.description}</pre>
            </details>
          )}
          {job.duplicates.length > 0 && (
            <div>
              <h3 className="mb-1 font-semibold">Auch gefunden bei</h3>
              <ul className="space-y-1 text-[0.857rem]">
                {job.duplicates.map((x) => (
                  <li key={x.id} className="flex items-center gap-2">
                    <Badge>{SOURCE_SHORT[x.source] ?? x.source}</Badge>
                    <span className="truncate text-muted">{x.title}</span>
                    {x.url && <Button variant="ghost" size="sm" onClick={() => void mutate(() => api.openExternal(x.url))}><ExternalLink className="size-3.5" />Öffnen</Button>}
                  </li>
                ))}
              </ul>
            </div>
          )}

          <Card className="space-y-3 p-4">
            <h3 className="font-semibold">In Bewerbung übernehmen</h3>
            <p className="text-[0.786rem] text-muted">Legt einen Bewerbungsentwurf an. Es wird nichts ausgefüllt, hochgeladen oder versendet.</p>
            {!job.company && (
              <Field label="Unternehmen (fehlt in der Quelle)">{(fid) => <Input id={fid} value={company} onChange={(e) => setCompany(e.target.value)} />}</Field>
            )}
            <div className="flex flex-wrap gap-2">
              {job.application_id ? (
                <Button onClick={() => { openDetail(job.application_id!); onClose(); }}><Briefcase className="size-4" />Bewerbung öffnen</Button>
              ) : (
                <>
                  <Button variant="primary" disabled={busy || !company.trim()} onClick={() => void takeOver(false)}><Briefcase className="size-4" />Als Entwurf übernehmen</Button>
                  <Button disabled={busy || !company.trim()} onClick={() => void takeOver(true)}><FileText className="size-4" />Übernehmen + Dokumente aus Master</Button>
                </>
              )}
              {job.url && <Button variant="ghost" onClick={() => void mutate(() => api.openExternal(job.url))}><ExternalLink className="size-4" />Originalanzeige</Button>}
            </div>
          </Card>
        </div>
      )}
    </Drawer>
  );
}

function Section({ title, text }: { title: string; text: string }) {
  return (
    <div>
      <h3 className="mb-1 font-semibold">{title}</h3>
      <pre className="font-sans text-[0.857rem] whitespace-pre-wrap text-fg/90">{text}</pre>
    </div>
  );
}

// --------------------------------------------------------------------------- Suchprofile

const LEVELS: Record<string, string> = { "": "Beliebig", student: "Student/Praktikum", entry: "Berufseinstieg", professional: "Berufserfahren", senior: "Senior", lead: "Leitung" };
const EMPLOYMENT: Record<string, string> = { fulltime: "Vollzeit", parttime: "Teilzeit", working_student: "Werkstudent", internship: "Praktikum", contract: "Befristet/Projekt" };
const SCHEDULE: Record<string, string> = { manual: "Manuell", daily: "Täglich", weekly: "Wöchentlich" };

function ProfilesView({ profiles, onRun, running }: { profiles: SearchProfile[]; onRun: (id: number) => void; running: boolean }) {
  const [edit, setEdit] = useState<SearchProfile | "new" | null>(null);
  return (
    <div className="space-y-3">
      <div className="flex items-center justify-between">
        <p className="text-[0.857rem] text-muted">Suchprofile steuern Suchbegriffe, Regionen, Filter, Quellen und Zeitplan. Geplante Läufe finden nur bei geöffneter App statt.</p>
        <Button variant="primary" size="sm" onClick={() => setEdit("new")}><Plus className="size-4" />Suchprofil</Button>
      </div>
      {profiles.length === 0 && (
        <Card><EmptyState icon={<Search className="size-6" />} title="Noch kein Suchprofil">Jobtitel werden aus deinem Master-Profil vorgeschlagen (deutsch und englisch).</EmptyState></Card>
      )}
      <div className="grid gap-3 lg:grid-cols-2">
        {profiles.map((p) => (
          <Card key={p.id} className="p-4">
            <div className="flex items-start gap-2">
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <h3 className="truncate font-semibold">{p.name}</h3>
                  {!p.enabled && <Badge>deaktiviert</Badge>}
                  <Badge>{SCHEDULE[p.schedule]}</Badge>
                </div>
                <p className="mt-1 text-[0.786rem] text-muted">{parseList(p.titles).join(" · ") || "Keine Titel"}</p>
                <p className="text-[0.786rem] text-muted">{parseList(p.regions).join(", ") || "Keine Region"} · {p.radius_km} km · {LEVELS[p.career_level]}</p>
                <p className="mt-1 text-[0.714rem] text-subtle">Quellen: {parseList(p.sources).map((s) => SOURCE_SHORT[s] ?? s).join(", ") || "Standard"} · letzter Lauf {p.last_run_at ? fmtDateTime(p.last_run_at) : "nie"}</p>
              </div>
              <Button size="sm" disabled={running || !p.enabled} onClick={() => onRun(p.id)}><Play className="size-3.5" />Starten</Button>
              <Button variant="ghost" size="icon" aria-label={`${p.name} bearbeiten`} onClick={() => setEdit(p)}><Pencil className="size-4" /></Button>
            </div>
          </Card>
        ))}
      </div>
      {edit && <ProfileDialog profile={edit === "new" ? null : edit} onClose={() => setEdit(null)} />}
    </div>
  );
}

function ProfileDialog({ profile, onClose }: { profile: SearchProfile | null; onClose: () => void }) {
  const sources = useData(() => api.discoverySources(), []);
  const portalOn = usePortalConsent().on;
  const [f, setF] = useState(() => ({
    name: profile?.name ?? "",
    titles: parseList(profile?.titles).join("\n"),
    keywords: profile?.keywords ?? "",
    regions: parseList(profile?.regions).join(", "),
    radius_km: profile?.radius_km ?? 25,
    remote: profile?.remote ?? "any",
    salary_min: profile?.salary_min?.toString() ?? "",
    industries: profile?.industries ?? "",
    career_level: profile?.career_level ?? "",
    employment_types: parseList(profile?.employment_types),
    exclude_keywords: profile?.exclude_keywords ?? "",
    exclude_companies: profile?.exclude_companies ?? "",
    sources: parseList(profile?.sources),
    schedule: profile?.schedule ?? "manual",
    enabled: profile?.enabled ?? true,
  }));
  const set = <K extends keyof typeof f>(k: K, v: (typeof f)[K]) => setF((x) => ({ ...x, [k]: v }));

  const suggest = async () => {
    const [p, exp] = await Promise.all([api.get("profile", 1), api.list("experience")]);
    const derived = deriveTitles(p.headline, exp.map((e) => e.title));
    if (!derived.length) {
      useApp.getState().toast("info", "Im Master-Profil sind keine Titel hinterlegt (Kopfzeile/Berufserfahrung).");
      return;
    }
    const cur = splitInput(f.titles.replace(/\n/g, ","));
    const merged = [...cur, ...derived.map((d) => d.title).filter((t) => !cur.some((c) => c.toLowerCase() === t.toLowerCase()))];
    set("titles", merged.join("\n"));
    if (!f.regions && p.preferred_regions) set("regions", p.preferred_regions);
    if (!f.salary_min && p.salary_min) set("salary_min", String(p.salary_min));
  };

  const save = async () => {
    const data = {
      name: f.name.trim(),
      titles: JSON.stringify(splitInput(f.titles.replace(/\n/g, ","))),
      keywords: f.keywords,
      regions: JSON.stringify(splitInput(f.regions)),
      radius_km: Number(f.radius_km) || 0,
      remote: f.remote,
      salary_min: f.salary_min ? Number(f.salary_min) : null,
      industries: f.industries,
      career_level: f.career_level,
      employment_types: JSON.stringify(f.employment_types),
      exclude_keywords: f.exclude_keywords,
      exclude_companies: f.exclude_companies,
      sources: JSON.stringify(f.sources),
      schedule: f.schedule,
      enabled: f.enabled,
    };
    const r = await mutate(() => (profile ? api.update("search_profile", profile.id, data) : api.create("search_profile", data)), "Suchprofil gespeichert");
    if (r) onClose();
  };

  const toggle = (k: "sources" | "employment_types", v: string) => set(k, f[k].includes(v) ? f[k].filter((x) => x !== v) : [...f[k], v]);

  return (
    <Dialog open onOpenChange={(o) => !o && onClose()} title={profile ? "Suchprofil bearbeiten" : "Neues Suchprofil"} className="w-[min(760px,94vw)]"
      footer={
        <>
          {profile && <span className="mr-auto"><ConfirmDeleteButton onConfirm={() => void mutate(() => api.remove("search_profile", profile.id), "Suchprofil gelöscht").then(onClose)} /></span>}
          <Button variant="ghost" onClick={onClose}>Abbrechen</Button>
          <Button variant="primary" disabled={!f.name.trim()} onClick={() => void save()}>Speichern</Button>
        </>
      }>
      <div className="grid gap-4 md:grid-cols-2">
        <Field label="Name">{(id) => <Input id={id} value={f.name} onChange={(e) => set("name", e.target.value)} placeholder="z. B. Data/Process OWL" />}</Field>
        <Field label="Zeitplan" hint="Nur bei geöffneter App">{(id) => (
          <Select id={id} value={f.schedule} onChange={(e) => set("schedule", e.target.value as typeof f.schedule)}>
            {Object.entries(SCHEDULE).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </Select>
        )}</Field>
        <div className="md:col-span-2">
          <Field label="Jobtitel (DE/EN, je Zeile einer)" hint={<button type="button" className="text-primary hover:underline" onClick={() => void suggest()}>Aus Master-Profil ableiten</button>}>
            {(id) => <Textarea id={id} rows={4} value={f.titles} onChange={(e) => set("titles", e.target.value)} />}
          </Field>
        </div>
        <Field label="Zusätzliche Stichworte" hint="kommagetrennt, zählen als Skills">{(id) => <Input id={id} value={f.keywords} onChange={(e) => set("keywords", e.target.value)} />}</Field>
        <Field label="Regionen" hint="kommagetrennt">{(id) => <Input id={id} value={f.regions} onChange={(e) => set("regions", e.target.value)} placeholder="Bielefeld, Gütersloh" />}</Field>
        <Field label="Umkreis (km)">{(id) => <Input id={id} type="number" min={0} max={200} value={f.radius_km} onChange={(e) => set("radius_km", Number(e.target.value))} />}</Field>
        <Field label="Arbeitsort">{(id) => (
          <Select id={id} value={f.remote} onChange={(e) => set("remote", e.target.value as typeof f.remote)}>
            <option value="any">Beliebig</option><option value="onsite">Vor Ort</option><option value="hybrid">Hybrid</option><option value="remote">Remote</option>
          </Select>
        )}</Field>
        <Field label="Mindestgehalt (€/Jahr)">{(id) => <Input id={id} type="number" value={f.salary_min} onChange={(e) => set("salary_min", e.target.value)} />}</Field>
        <Field label="Karrierestufe">{(id) => (
          <Select id={id} value={f.career_level} onChange={(e) => set("career_level", e.target.value as typeof f.career_level)}>
            {Object.entries(LEVELS).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </Select>
        )}</Field>
        <Field label="Branchen" hint="Information; Branchenfilter je Quelle nicht verfügbar">{(id) => <Input id={id} value={f.industries} onChange={(e) => set("industries", e.target.value)} />}</Field>
        <Field label="Ausschlussbegriffe" hint="kommagetrennt, z. B. Zeitarbeit">{(id) => <Input id={id} value={f.exclude_keywords} onChange={(e) => set("exclude_keywords", e.target.value)} />}</Field>
        <Field label="Ausgeschlossene Unternehmen">{(id) => <Input id={id} value={f.exclude_companies} onChange={(e) => set("exclude_companies", e.target.value)} />}</Field>
        <div>
          <p className="mb-1.5 text-[0.786rem] font-medium text-muted">Anstellungsart</p>
          <div className="flex flex-wrap gap-1.5">
            {Object.entries(EMPLOYMENT).map(([k, v]) => (
              <button key={k} type="button" aria-pressed={f.employment_types.includes(k)} onClick={() => toggle("employment_types", k)}
                className={cn("rounded-lg border px-2 py-1 text-[0.786rem]", f.employment_types.includes(k) ? "border-primary bg-primary/14 text-fg" : "border-line text-muted")}>{v}</button>
            ))}
          </div>
        </div>
        <div className="md:col-span-2">
          <p className="mb-1.5 text-[0.786rem] font-medium text-muted">Automatische Quellen (leer = alle automatischen)</p>
          <div className="flex flex-wrap gap-1.5">
            {(sources.data ?? []).filter((s) => s.access === "automated").map((s) => (
              <button key={s.key} type="button" aria-pressed={f.sources.includes(s.key)} onClick={() => toggle("sources", s.key)}
                className={cn("rounded-lg border px-2 py-1 text-[0.786rem]", f.sources.includes(s.key) ? "border-primary bg-primary/14 text-fg" : "border-line text-muted")}>{s.name}</button>
            ))}
          </div>
          {portalOn ? (
            <>
              <p className="mt-2.5 mb-1.5 flex items-center gap-1 text-[0.786rem] font-medium text-warning"><TriangleAlert className="size-3.5" />Portalsuche (Opt-in, gegen die AGB der Portale)</p>
              <div className="flex flex-wrap gap-1.5" data-testid="profile-portals">
                {(sources.data ?? []).filter((s) => s.portal_search).map((s) => (
                  <button key={s.key} type="button" aria-pressed={f.sources.includes(s.key)} onClick={() => toggle("sources", s.key)}
                    className={cn("rounded-lg border px-2 py-1 text-[0.786rem]", f.sources.includes(s.key) ? "border-warning bg-warning/14 text-fg" : "border-line text-muted")}>{s.name}</button>
                ))}
              </div>
              <p className="mt-1 text-[0.714rem] text-subtle">Je Portal höchstens zwei Ergebnisseiten pro Lauf (erste zwei Jobtitel, erste Region), 10–20 s Abstand. XING und stellenanzeigen.de nur Import/assistiert.</p>
            </>
          ) : (
            <p className="mt-1 text-[0.714rem] text-subtle">Portale wie Indeed, StepStone, LinkedIn oder XING werden standardmäßig nicht automatisiert abgefragt (Nutzungsbedingungen) – dafür Import, assistierter Modus oder die Opt-in-Portalsuche unter „Quellen“.</p>
          )}
        </div>
        <LabeledSwitch checked={f.enabled} onChange={(v) => set("enabled", v)} label="Aktiv" />
      </div>
    </Dialog>
  );
}

// --------------------------------------------------------------------------- Watchlist

const ATS: Record<string, string> = { url: "Karriereseite (URL)", greenhouse: "Greenhouse", lever: "Lever", personio: "Personio", smartrecruiters: "SmartRecruiters" };

function WatchlistView() {
  const list = useData(() => api.list("watchlist"), []);
  const [edit, setEdit] = useState<WatchEntry | "new" | null>(null);
  return (
    <div className="space-y-3">
      <div className="flex items-center justify-between">
        <p className="text-[0.857rem] text-muted">Wunschunternehmen werden bei Suchläufen mit der Quelle „Karriereseiten“ geprüft – über offizielle ATS-Schnittstellen oder strukturierte Daten der Karriereseite (robots.txt wird beachtet).</p>
        <Button variant="primary" size="sm" onClick={() => setEdit("new")}><Plus className="size-4" />Unternehmen</Button>
      </div>
      {!list.data?.length && <Card><EmptyState icon={<Building2 className="size-6" />} title="Watchlist ist leer" /></Card>}
      <div className="grid gap-2 lg:grid-cols-2">
        {(list.data ?? []).map((w) => (
          <Card key={w.id} className="flex items-center gap-3 p-3">
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2"><span className="font-medium">{w.name}</span><Badge>{ATS[w.ats]}</Badge>{!w.enabled && <Badge>aus</Badge>}</div>
              <p className="truncate text-[0.786rem] text-muted">{w.ats === "url" ? w.careers_url : w.ats_token}</p>
              <p className="text-[0.714rem] text-subtle">{w.last_checked_at ? `${fmtDateTime(w.last_checked_at)} – ${w.last_status}` : "noch nicht geprüft"}</p>
            </div>
            <Button variant="ghost" size="icon" aria-label={`${w.name} bearbeiten`} onClick={() => setEdit(w)}><Pencil className="size-4" /></Button>
          </Card>
        ))}
      </div>
      {edit && <WatchDialog entry={edit === "new" ? null : edit} onClose={() => setEdit(null)} />}
    </div>
  );
}

function WatchDialog({ entry, onClose }: { entry: WatchEntry | null; onClose: () => void }) {
  const [f, setF] = useState({ name: entry?.name ?? "", ats: entry?.ats ?? "url", ats_token: entry?.ats_token ?? "", careers_url: entry?.careers_url ?? "", notes: entry?.notes ?? "", enabled: entry?.enabled ?? true });
  const valid = f.name.trim() && (f.ats === "url" ? /^https?:\/\//.test(f.careers_url) : /^[A-Za-z0-9._-]+$/.test(f.ats_token));
  const save = async () => {
    const r = await mutate(() => (entry ? api.update("watchlist", entry.id, f) : api.create("watchlist", f)), "Gespeichert");
    if (r) onClose();
  };
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()} title={entry ? "Unternehmen bearbeiten" : "Unternehmen beobachten"}
      footer={
        <>
          {entry && <span className="mr-auto"><ConfirmDeleteButton onConfirm={() => void mutate(() => api.remove("watchlist", entry.id), "Entfernt").then(onClose)} /></span>}
          <Button variant="ghost" onClick={onClose}>Abbrechen</Button>
          <Button variant="primary" disabled={!valid} onClick={() => void save()}>Speichern</Button>
        </>
      }>
      <div className="space-y-4">
        <Field label="Unternehmen">{(id) => <Input id={id} value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />}</Field>
        <Field label="Quelle">{(id) => (
          <Select id={id} value={f.ats} onChange={(e) => setF({ ...f, ats: e.target.value as WatchEntry["ats"] })}>
            {Object.entries(ATS).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </Select>
        )}</Field>
        {f.ats === "url" ? (
          <Field label="Karriereseite (URL)" hint="Seite mit Stellenliste oder einzelner Anzeige">{(id) => <Input id={id} value={f.careers_url} onChange={(e) => setF({ ...f, careers_url: e.target.value })} placeholder="https://karriere.beispiel.de/jobs" />}</Field>
        ) : (
          <Field label="Kennung beim ATS" hint={f.ats === "personio" ? "z. B. „firma“ aus firma.jobs.personio.de" : "Board-/Firmenkennung aus der Karriereseiten-Adresse"}>
            {(id) => <Input id={id} value={f.ats_token} onChange={(e) => setF({ ...f, ats_token: e.target.value })} />}
          </Field>
        )}
        <Field label="Notizen">{(id) => <Input id={id} value={f.notes} onChange={(e) => setF({ ...f, notes: e.target.value })} />}</Field>
        <LabeledSwitch checked={f.enabled} onChange={(v) => setF({ ...f, enabled: v })} label="Bei Suchläufen prüfen" />
      </div>
    </Dialog>
  );
}

// --------------------------------------------------------------------------- Quellen

const ACCESS: Record<string, { label: string; color: string }> = {
  automated: { label: "Automatisch", color: "var(--c-success)" },
  import_only: { label: "Import + assistiert", color: "var(--c-warning)" },
  import: { label: "Import", color: "var(--c-primary)" },
};

export function SourcesView() {
  const sources = useData(() => api.discoverySources(), []);
  const settings = useData(() => api.settingsGetAll(), []);
  const showAlert = settings.data?.[SETTING_SHOW_ALERT_IMPORT] === true;
  const [feedsFor, setFeedsFor] = useState<JobSource | null>(null);
  const portal = usePortalConsent();
  return (
    <div className="space-y-4">
      <PortalSearchCard consent={portal} />
      <div className="grid gap-3 lg:grid-cols-2">
        {(sources.data ?? []).filter((s) => s.key !== "mail" || showAlert).map((s) => (
          <Card key={s.key} className="p-4">
            <div className="flex items-start gap-2">
              <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-center gap-2">
                  <h3 className="font-semibold">{s.name}</h3>
                  <Badge color={ACCESS[s.access].color}>{ACCESS[s.access].label}</Badge>
                  {s.verified ? <Badge color="var(--c-success)"><BadgeCheck className="size-3" />geprüft</Badge> : <Badge title="Gegen den echten Dienst nicht live verifiziert">nicht live verifiziert</Badge>}
                  {s.portal_search && portal.on && <Badge color="var(--c-warning)">Portalsuche aktiv</Badge>}
                </div>
                {s.blocked_until && <p className="mt-1 text-[0.714rem] text-danger">Nach Sperre pausiert bis {fmtDateTime(s.blocked_until)} – wird nicht umgangen.</p>}
                <p className="mt-1.5 text-[0.786rem] text-muted">{s.note}</p>
                {s.last_run_at && (
                  <p className={cn("mt-1 text-[0.714rem]", s.last_status === "error" || s.last_status === "blocked" ? "text-danger" : "text-subtle")}>
                    Zuletzt {fmtDateTime(s.last_run_at)}: {s.last_status}{s.last_error && ` – ${s.last_error}`}
                  </p>
                )}
                {s.key === "rss" && (
                  <Button variant="ghost" size="sm" className="mt-1 -ml-2" onClick={() => setFeedsFor(s)}>Feeds bearbeiten ({s.config.feeds?.length ?? 0})</Button>
                )}
              </div>
              {(s.access === "automated" || (s.portal_search && portal.on)) && (
                <Switch checked={s.enabled} onChange={(v) => void mutate(() => api.discoverySourceSet(s.key, v))} label={`${s.name} aktiv`} />
              )}
            </div>
          </Card>
        ))}
      </div>
      <BrowserSetupCard />
      {feedsFor && <FeedsDialog source={feedsFor} onClose={() => setFeedsFor(null)} />}
    </div>
  );
}

const PORTAL_ENABLED = "discovery.portal_search";
const PORTAL_CONSENT = "discovery.portal_consent_at";

function usePortalConsent() {
  const settings = useData(() => api.settingsGetAll(), []);
  const at = settings.data?.[PORTAL_CONSENT];
  return { on: settings.data?.[PORTAL_ENABLED] === true && typeof at === "string" && at !== "", at: typeof at === "string" ? at : null };
}

const RISKS = [
  "StepStone, Indeed und LinkedIn untersagen automatisiertes Auslesen in ihren Nutzungsbedingungen. Die Nutzung verstößt dagegen; das Risiko (z. B. Sperre der IP-Adresse oder eines Kontos, rechtliche Folgen) trägt allein der Nutzer.",
  "Gelesen wird nur die öffentliche Ergebnisliste ohne Anmeldung – nie mit deinem Konto. Keine Detailseiten, keine Bewerbungen, kein Versand.",
  "Höchstens zwei Ergebnisseiten je Portal und Suchlauf, 10–20 Sekunden Abstand zwischen Seitenaufrufen, 30 Minuten Zwischenspeicher.",
  "Captcha, Login-Aufforderung oder Sperre (HTTP 403/429/999) beenden die Abfrage sofort; das Portal pausiert dann 24 Stunden. Es gibt keine Umgehung und keine Tarnung des Browsers.",
  "Die Erkennung beruht auf dem Seitenaufbau der Portale (nicht live verifiziert) und kann bei Layoutänderungen ausfallen – dann wird das gemeldet, nichts erfunden.",
];

function PortalSearchCard({ consent }: { consent: { on: boolean; at: string | null } }) {
  const [open, setOpen] = useState(false);
  const [accepted, setAccepted] = useState(false);
  const enable = async () => {
    const r = await mutate(() => api.discoveryPortalConsent(true, accepted), "Portalsuche aktiviert");
    if (r) {
      setOpen(false);
      setAccepted(false);
    }
  };
  return (
    <Card className={cn("p-4", consent.on && "border-warning/50")} data-testid="portal-search-card">
      <div className="flex flex-wrap items-start gap-3">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="font-semibold">Portalsuche: StepStone, Indeed, LinkedIn (Opt-in)</h3>
            <Badge color={consent.on ? "var(--c-warning)" : "var(--c-muted)"}>{consent.on ? "aktiv" : "aus"}</Badge>
            <Badge title="Gegen die echten Portale nicht live verifiziert">nicht live verifiziert</Badge>
          </div>
          <p className="mt-1.5 text-[0.786rem] text-muted">
            Liest bei Suchläufen die öffentlichen Ergebnislisten der Portale über den lokalen Browser (Einrichtung unten). Verstößt gegen deren Nutzungsbedingungen – nur auf eigenes Risiko.
            {consent.on && consent.at && <> Eingewilligt am {fmtDateTime(consent.at)}. Portale im Suchprofil auswählen.</>}
          </p>
        </div>
        {consent.on
          ? <Button size="sm" onClick={() => void mutate(() => api.discoveryPortalConsent(false, false), "Portalsuche deaktiviert")}>Deaktivieren</Button>
          : <Button size="sm" variant="ghost" onClick={() => setOpen(true)}><TriangleAlert className="size-3.5 text-warning" />Aktivieren …</Button>}
      </div>
      <Dialog open={open} onOpenChange={setOpen} title="Portalsuche aktivieren?" className="w-[min(640px,94vw)]"
        description="Bitte lies die folgenden Punkte. Ohne Bestätigung bleibt die Funktion aus; du kannst sie jederzeit wieder deaktivieren."
        footer={<><Button variant="ghost" onClick={() => setOpen(false)}>Abbrechen</Button><Button variant="primary" disabled={!accepted} onClick={() => void enable()}>Auf eigenes Risiko aktivieren</Button></>}>
        <div className="space-y-3 text-[0.857rem]" data-testid="portal-consent">
          <ul className="list-disc space-y-1.5 pl-5 text-muted">{RISKS.map((r) => <li key={r}>{r}</li>)}</ul>
          <label className={cn("flex items-start gap-2 rounded-lg p-2", accepted ? "bg-warning/10" : "bg-hover")}>
            <input type="checkbox" className="mt-0.5 accent-[var(--c-warning)]" checked={accepted} onChange={(e) => setAccepted(e.target.checked)} />
            <span>Ich habe die Risiken verstanden und nutze die Portalsuche auf eigene Verantwortung.</span>
          </label>
        </div>
      </Dialog>
    </Card>
  );
}

function FeedsDialog({ source, onClose }: { source: JobSource; onClose: () => void }) {
  const [text, setText] = useState((source.config.feeds ?? []).join("\n"));
  const save = async () => {
    const feeds = text.split("\n").map((x) => x.trim()).filter(Boolean);
    const r = await mutate(() => api.discoverySourceSet(source.key, source.enabled, { feeds }).then(() => true), "Feeds gespeichert");
    if (r) onClose();
  };
  return (
    <Dialog open onOpenChange={(o) => !o && onClose()} title="RSS-/Atom-Feeds" description="Eine Adresse pro Zeile (http/https)."
      footer={<><Button variant="ghost" onClick={onClose}>Abbrechen</Button><Button variant="primary" onClick={() => void save()}>Speichern</Button></>}>
      <Textarea aria-label="Feed-Adressen" rows={8} value={text} onChange={(e) => setText(e.target.value)} placeholder="https://karriere.beispiel.de/jobs.rss" />
    </Dialog>
  );
}

export function BrowserSetupCard() {
  const status = useData(() => api.browserStatus(), []);
  const [busy, setBusy] = useState(false);
  const [render, setRender] = useState(false);
  const [path, setPath] = useState("");
  useEffect(() => {
    void api.settingsGetAll().then((s) => {
      setRender(s["discovery.browser_render"] === true);
      setPath(typeof s["discovery.browser_path"] === "string" ? (s["discovery.browser_path"] as string) : "");
    });
  }, []);
  const st = status.data;
  const ready = !!st?.node && !!st.playwright;
  const setup = async () => {
    setBusy(true);
    await mutate(() => api.browserSetup(), "playwright-core installiert");
    setBusy(false);
  };
  const statusText = useMemo(() => {
    if (!st) return "…";
    if (!st.node) return "Node.js nicht gefunden – Browsermodus deaktiviert";
    if (!st.playwright) return `Node.js ${st.node} gefunden, playwright-core fehlt`;
    return `Bereit (Node.js ${st.node}, Browser: ${st.channel})${st.running ? " – läuft" : ""}`;
  }, [st]);
  return (
    <Card>
      <CardHeader title="Browser-Automatisierung (optional)" icon={<Globe className="size-4" />} subtitle="Lokaler Playwright-Sidecar: assistierter Modus für Portale und Rendering von JavaScript-Karriereseiten. Höchstens ein Browser, wird nach 5 Minuten Leerlauf beendet." />
      <div className="space-y-3 px-5 pb-5">
        <p className={cn("text-[0.857rem]", ready ? "text-success" : "text-muted")} data-testid="browser-status">{statusText}</p>
        {st && st.node && !st.playwright && (
          <div className="flex items-center gap-3">
            <Button disabled={busy} onClick={() => void setup()}>{busy && <Spinner />}playwright-core einrichten</Button>
            <span className="text-[0.714rem] text-subtle">Führt „npm install {st.package}“ in {st.dir} aus (ohne Browser-Download; genutzt wird {st.channel}).</span>
          </div>
        )}
        <LabeledSwitch checked={render} onChange={(v) => { setRender(v); void mutate(() => api.settingsSet("discovery.browser_render", v)); }} label="JavaScript-Karriereseiten im Hintergrund rendern (nur wenn robots.txt es erlaubt)" />
        <Field label="Eigener Browserpfad (optional)" hint="Leer = installierter Microsoft Edge (Windows) bzw. Chrome">
          {(id) => <Input id={id} value={path} onChange={(e) => setPath(e.target.value)} onBlur={() => void mutate(() => api.settingsSet("discovery.browser_path", path.trim()))} />}
        </Field>
        <p className="text-[0.714rem] text-subtle">Keine Captcha-Umgehung, keine Formularbefüllung, keine Logins, kein Upload. Blockierte Seiten werden gemeldet und nicht wiederholt.</p>
      </div>
    </Card>
  );
}
