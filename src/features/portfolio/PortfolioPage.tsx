import { useEffect, useMemo, useState, type ReactNode } from "react";
import { ArrowRight, Bot, ChevronLeft, ChevronRight, Cpu, Database, FlaskConical, Gauge, Layers, Lightbulb, Lock, Server, ShieldCheck, Target, Workflow } from "lucide-react";
import { api } from "@/lib/api";
import { useData, usePolling } from "@/lib/useData";
import { useApp } from "@/store";
import { useAi } from "@/features/ai/store";
import { Topbar } from "@/components/layout";
import { Badge, Button, Card, cn } from "@/components/ui";
import { fmtBytes } from "@/lib/domain/format";
import { t } from "@/lib/i18n";
import type { WfGraph, WfNodeType } from "@/lib/types";
import { OriginBadge, minutes, pct } from "../analytics/shared";

type Section = { id: string; title: string; icon: ReactNode; body: ReactNode };

/** Knoten eines Workflows in Ebenen (längster Pfad ab Auslöser) für eine kompakte Darstellung. */
export function layers(g: WfGraph): string[][] {
  const depth = new Map<string, number>(g.nodes.map((n) => [n.id, 0]));
  for (let i = 0; i < g.nodes.length; i++) {
    let changed = false;
    for (const e of g.edges) {
      const d = (depth.get(e.source) ?? 0) + 1;
      if (d > (depth.get(e.target) ?? 0)) {
        depth.set(e.target, d);
        changed = true;
      }
    }
    if (!changed) break;
  }
  const out: string[][] = [];
  for (const n of g.nodes) (out[depth.get(n.id) ?? 0] ??= []).push(n.id);
  return out.filter(Boolean);
}

const CAT_COLOR: Record<string, string> = {
  trigger: "var(--c-primary)", agent: "var(--c-ai)", condition: "var(--c-warning)", data: "var(--c-subtle)",
  approval: "var(--c-danger)", integration: "var(--c-success)", action: "var(--c-success)",
};

function WorkflowDiagram() {
  const data = useData(async () => {
    const [list, cat] = await Promise.all([api.workflowList(), api.workflowCatalog()]);
    return { list: list.filter((w) => w.builtin_key), types: new Map<string, WfNodeType>(cat.nodes.map((n) => [n.key, n])) };
  });
  const [idx, setIdx] = useState(0);
  if (!data.data) return <p className="text-muted">{data.error ?? t("Lade Workflows …")}</p>;
  const wf = data.data.list[idx];
  if (!wf) return <p className="text-muted">{t("Keine Vorlagen vorhanden.")}</p>;
  const byId = new Map(wf.graph.nodes.map((n) => [n.id, n]));
  return (
    <div className="space-y-3" data-testid="pf-workflow">
      <div className="flex flex-wrap gap-1.5">
        {data.data.list.map((w, i) => (
          <button key={w.id} type="button" onClick={() => setIdx(i)} aria-pressed={i === idx}
            className={cn("rounded-full border px-2.5 py-0.5 text-[0.786rem]", i === idx ? "border-primary bg-primary/10" : "border-line text-muted hover:text-fg")}>{w.name}</button>
        ))}
      </div>
      <p className="text-[0.786rem] text-muted">{wf.description}</p>
      <div className="flex items-stretch gap-2 overflow-x-auto pb-2">
        {layers(wf.graph).map((col, i) => (
          <div key={i} className="flex items-center gap-2">
            {i > 0 && <ArrowRight className="size-4 shrink-0 text-subtle" />}
            <div className="flex flex-col gap-1.5">
              {col.map((id) => {
                const n = byId.get(id)!;
                const tp = data.data!.types.get(n.type);
                const color = CAT_COLOR[tp?.category ?? "data"];
                return (
                  <div key={id} className="w-40 rounded-lg border px-2 py-1.5 text-[0.714rem]" style={{ borderColor: `color-mix(in srgb, ${color} 45%, transparent)`, background: `color-mix(in srgb, ${color} 8%, transparent)` }} title={tp?.description}>
                    <div className="font-medium text-fg">{n.label || tp?.name || n.type}</div>
                    <div className="text-subtle">{tp?.name}{tp?.uses_ai ? ` · ${t("KI")}` : ""}</div>
                  </div>
                );
              })}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

function AgentDiagram() {
  const ai = useAi((s) => s.status);
  const agents = ai?.agents ?? [];
  return (
    <div className="grid gap-3 md:grid-cols-[1fr_auto_1fr]" data-testid="pf-agents">
      <div className="grid content-start gap-1.5">
        {agents.slice(0, Math.ceil(agents.length / 2)).map((a) => <AgentBox key={a.key} a={a} />)}
      </div>
      <div className="flex flex-col items-center justify-center gap-2 px-2 text-center">
        <div className="rounded-xl border border-ai/50 bg-ai/10 px-4 py-3 text-[0.786rem]">
          <Bot className="mx-auto mb-1 size-5 text-ai" />
          <div className="font-medium">{t(t("KI-Warteschlange"))}</div>
          <div className="text-subtle">{t("1 Worker · sequenziell · Cache")}</div>
        </div>
        <div className="text-[0.714rem] text-subtle">↓</div>
        <div className="rounded-xl border border-line px-4 py-2 text-[0.786rem]">
          <Server className="mx-auto mb-1 size-4 text-muted" />
          {t("Ollama (lokal, Loopback)")}
          <div className="text-subtle">{ai?.model ?? t("kein Modell verbunden")}</div>
        </div>
      </div>
      <div className="grid content-start gap-1.5">
        {agents.slice(Math.ceil(agents.length / 2)).map((a) => <AgentBox key={a.key} a={a} />)}
      </div>
    </div>
  );
}

function AgentBox({ a }: { a: { key: string; name: string; description: string; phase: number | null } }) {
  return (
    <div className={cn("rounded-lg border border-line px-2.5 py-1.5 text-[0.714rem]", a.phase != null && "opacity-50")} title={a.description}>
      <div className="flex items-center gap-1.5 font-medium text-fg">{a.name}{a.phase != null && <Badge>{t("Phase {p}", { p: a.phase })}</Badge>}</div>
      <div className="line-clamp-2 text-subtle">{a.description}</div>
    </div>
  );
}

function Layer({ title, items, tone }: { title: string; items: string[]; tone: string }) {
  return (
    <div className="rounded-xl border px-3 py-2" style={{ borderColor: `color-mix(in srgb, ${tone} 40%, transparent)`, background: `color-mix(in srgb, ${tone} 6%, transparent)` }}>
      <div className="mb-1 text-[0.714rem] font-semibold tracking-wide uppercase" style={{ color: tone }}>{title}</div>
      <div className="flex flex-wrap gap-1.5">{items.map((i) => <span key={i} className="rounded-md bg-hover px-1.5 py-0.5 text-[0.714rem]">{i}</span>)}</div>
    </div>
  );
}

function ImpactLive() {
  const data = useData(async () => {
    const [rep, imp] = await Promise.all([api.analyticsReport(), api.analyticsImpact()]);
    return { rep, imp };
  });
  const d = data.data;
  if (!d) return <p className="text-muted">{data.error ?? "…"}</p>;
  const iv = d.rep.funnel.find((f) => f.status === "interview");
  const rows: [string, string, "measured" | "derived"][] = [
    [t("Bewerbungen erfasst"), String(d.rep.applications.total), "measured"],
    [t("Interviewquote"), pct(iv?.rate), "measured"],
    [t("Automatisierungsgrad"), pct(d.rep.automation.rate), "measured"],
    [t("Zeitersparnis"), minutes(d.imp.totals.saved_min), "derived"],
    [t("KI-Kosten gesamt"), `${(d.rep.costs.total?.cost_eur ?? 0).toFixed(2)} €`, "measured"],
  ];
  return (
    <div className="grid gap-2 sm:grid-cols-2 xl:grid-cols-5" data-testid="pf-impact">
      {rows.map(([l, v, o]) => (
        <Card key={l} className="p-3">
          <div className="flex items-center justify-between text-[0.714rem] text-muted">{l}<OriginBadge origin={o} /></div>
          <div className="mt-1 text-[1.3rem] font-semibold tabular-nums">{v}</div>
        </Card>
      ))}
      {d.imp.totals.compared === 0 && <p className="text-[0.714rem] text-subtle sm:col-span-2 xl:col-span-5">{t("Zeitersparnis erscheint, sobald Referenzzeiten unter Analytics → Business Impact eingetragen sind.")}</p>}
    </div>
  );
}

function ResourcesLive() {
  const sys = usePolling(() => api.systemStats(), 5000);
  return (
    <div className="grid gap-2 sm:grid-cols-3">
      <Card className="p-3 text-[0.786rem]"><div className="text-muted">{t("App-Speicher (gemessen)")}</div><div className="text-[1.2rem] tabular-nums">{fmtBytes(sys?.app_memory)}</div></Card>
      <Card className="p-3 text-[0.786rem]"><div className="text-muted">{t("Datenbank")}</div><div className="text-[1.2rem] tabular-nums">{fmtBytes(sys?.db_size)}</div></Card>
      <Card className="p-3 text-[0.786rem]"><div className="text-muted">{t("RAM gesamt")}</div><div className="text-[1.2rem] tabular-nums">{fmtBytes(sys?.total_memory)}</div></Card>
    </div>
  );
}

const List = ({ items }: { items: string[] }) => <ul className="list-disc space-y-1.5 pl-5 text-[0.857rem]">{items.map((i) => <li key={i}>{i}</li>)}</ul>;

/** Interaktive Projektpräsentation (O2) – Abschnitte per Klick oder Pfeiltasten; Zahlen live aus der App. */
export function PortfolioPage() {
  const demo = useApp((s) => s.demo);
  const navigate = useApp((s) => s.navigate);
  const sections: Section[] = useMemo(() => [
    { id: "problem", title: t("Problem"), icon: <Target className="size-4" />, body: (
      <List items={[
        t("Bewerbungen verteilen sich auf Portale, E-Mail-Postfächer, Dokumente und Kalender – der Überblick entsteht von Hand."),
        t("Unterlagen werden für jede Stelle neu angepasst; Interviewvorbereitung und Nachfassen kosten viel Zeit."),
        t("Cloud-KI-Werkzeuge verlangen persönliche Daten und laufende Kosten."),
        t("Zielgerät: Windows-Laptop mit 8 GB RAM – ohne Server, ohne Docker, ohne Abo."),
      ]} />
    ) },
    { id: "architecture", title: t("Architektur"), icon: <Layers className="size-4" />, body: (
      <div className="space-y-2" data-testid="pf-architecture">
        <Layer tone="var(--c-primary)" title={t("Oberfläche (WebView, React 19 + TypeScript)")} items={["Dashboard", t("Kanban"), "Document Studio", "Job Discovery", "Inbox", "Calendar", "Interview Center", "Workflow Center", "Analytics"]} />
        <div className="text-center text-[0.714rem] text-subtle">{t("↓ IPC – nur feste App-Commands, kein SQL, keine Pfade, keine Shell")}</div>
        <Layer tone="var(--c-ai)" title={t("Kern (Rust, Tauri 2)")} items={[t("Whitelist-CRUD"), t("Migrationen"), "Matching", t("KI-Warteschlange"), t("Agenten + Belegprüfung"), t("Workflow-Engine"), t("LaTeX-Runner"), t("PDF-Mappe"), t("SSRF-Filter"), "IMAP/SMTP", "OAuth PKCE", "Analytics"]} />
        <div className="text-center text-[0.714rem] text-subtle">↓</div>
        <Layer tone="var(--c-success)" title={t("Lokal")} items={["SQLite (WAL)", "Ollama", "MiKTeX / pdflatex", "whisper.cpp", t("Windows-Anmeldeinformationen")]} />
        <Layer tone="var(--c-warning)" title={t("Optional extern (nur nach Einrichtung)")} items={[t("Gmail / Google Kalender"), "GMX / WEB.DE", t("Bundesagentur-API, ATS-Feeds"), t("Unternehmenswebsites, Wikipedia")]} />
      </div>
    ) },
    { id: "workflows", title: t("Workflows"), icon: <Workflow className="size-4" />, body: <WorkflowDiagram /> },
    { id: "agents", title: t("Agenten"), icon: <Bot className="size-4" />, body: (
      <div className="space-y-3">
        <AgentDiagram />
        <p className="text-[0.786rem] text-muted">{t("Agenten haben keine Werkzeuge: Sie liefern JSON nach Schema, das in Rust geprüft wird. Unbelegte Angaben werden entfernt; Ergebnisse sind Vorschläge, die erst nach Bestätigung übernommen werden.")}</p>
      </div>
    ) },
    { id: "stack", title: t("Stack"), icon: <Cpu className="size-4" />, body: (
      <div className="grid gap-2 sm:grid-cols-2">
        {[[t("Desktop"), "Tauri 2, Rust, WebView2"], [t("Oberfläche"), "React 19, TypeScript, Vite, Tailwind CSS, Radix, Lucide"], [t("Editor"), t("Tiptap/ProseMirror, CodeMirror, PDF.js")], [t("Diagramme"), "Recharts, React Flow"],
          [t("Daten"), t("SQLite (rusqlite), Migrationen")], [t("KI"), t("Ollama (qwen2.5:1.5b), JSON-Schema-Ausgabe")], [t("Dokumente"), t("LaTeX (MiKTeX/pdflatex), Bewerbungsmappe als PDF (lopdf)")], [t("Tests"), t("cargo test, Vitest, WebDriver-E2E (tauri-driver)")]]
          .map(([k, v]) => <Card key={k} className="p-3 text-[0.786rem]"><div className="text-subtle">{k}</div><div>{v}</div></Card>)}
      </div>
    ) },
    { id: "impact", title: t("Impact"), icon: <Gauge className="size-4" />, body: (
      <div className="space-y-2">
        <ImpactLive />
        <Button size="sm" variant="ghost" onClick={() => navigate("analytics")}>{t("Alle Kennzahlen in Analytics")}<ArrowRight className="size-3.5" /></Button>
      </div>
    ) },
    { id: "privacy", title: t("Datenschutz"), icon: <ShieldCheck className="size-4" />, body: (
      <List items={[
        t("Local-first: alle Daten in SQLite im App-Verzeichnis, keine Telemetrie."),
        t("KI nur lokal (Ollama); Cloud-Anbieter gesperrt, Budget 0 €."),
        t("Passwörter und Tokens nur im Windows-Anmeldeinformationsspeicher, nie in der Datenbank."),
        t("Kein Versand ohne Freigabe: E-Mails nur als Entwurf, Senden einzeln per Klick."),
        t("Externe Inhalte sind Daten: Schutz gegen SSRF, XSS, ZIP-Slip und Prompt-Injection."),
        t("Demo-Modus mit eigener Datenbank und gesperrten externen Aktionen für Präsentationen."),
      ]} />
    ) },
    { id: "resources", title: t("Ressourcen"), icon: <Database className="size-4" />, body: (
      <div className="space-y-3">
        <ResourcesLive />
        <List items={[
          t("Seiten und schwere Bibliotheken werden erst bei Bedarf geladen."),
          t("Ein KI-Worker, ein Compilerprozess, Spracherkennung nur bei freiem RAM und ohne laufende KI."),
          t("Abgleiche und Zähler nur bei sichtbarem Fenster."),
        ]} />
      </div>
    ) },
    { id: "lessons", title: t("Lessons Learned"), icon: <Lightbulb className="size-4" />, body: (
      <List items={[
        t("Kleine lokale Modelle brauchen enge Schemas und eine Prüfung jeder Aussage gegen die Quelle – sonst entstehen plausible, aber falsche Angaben."),
        t("Deterministische Regeln zuerst: Matching, Klassifikation, Fragen und Auswertungen funktionieren ohne KI und sind nachvollziehbar."),
        t("End-to-End-Tests mit Attrappen fanden echte Fehler: einen Deadlock bei doppelter Datenbanksperre, einen falsch benannten Fehlerstatus, Begriffsklärungsseiten bei Wikipedia."),
        t("Tabellen-Neuaufbau in SQLite braucht abgeschaltete Fremdschlüssel während der Migration, sonst löschen Kaskaden Daten."),
        t("Messwerte ehrlich kennzeichnen: ohne eigene Referenzzeit keine Zeitersparnis."),
      ]} />
    ) },
  ], [navigate]);
  const [i, setI] = useState(0);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement | null)?.closest("input, textarea, select, [contenteditable]")) return;
      if (e.key === "ArrowRight") setI((x) => Math.min(sections.length - 1, x + 1));
      if (e.key === "ArrowLeft") setI((x) => Math.max(0, x - 1));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [sections.length]);
  const s = sections[i];
  return (
    <div className="flex h-full flex-col">
      <Topbar title={t("Projektpräsentation")} subtitle={t("CAREER OS – lokales Karriere-Betriebssystem · Pfeiltasten ← → zum Blättern")}
        actions={demo ? <Badge color="var(--c-ai)"><FlaskConical className="size-3" />{t("Demo-Daten")}</Badge> : <Badge><Lock className="size-3" />{t("Echte Daten – für Vorführungen Demo-Modus nutzen")}</Badge>} />
      <div className="flex min-h-0 flex-1 gap-5 px-7 py-6">
        <nav className="w-52 shrink-0 space-y-0.5" aria-label={t("Abschnitte")}>
          {sections.map((x, n) => (
            <button key={x.id} type="button" onClick={() => setI(n)} aria-current={n === i ? "step" : undefined} data-testid={`pf-nav-${x.id}`}
              className={cn("flex w-full items-center gap-2 rounded-lg px-3 py-2 text-left text-[0.857rem]", n === i ? "bg-primary/14 text-fg" : "text-muted hover:bg-hover hover:text-fg")}>
              <span className="text-subtle tabular-nums">{n + 1}</span>{x.icon}{x.title}
            </button>
          ))}
        </nav>
        <Card className="flex min-w-0 flex-1 flex-col p-6" data-testid={`pf-section-${s.id}`}>
          <h2 className="mb-4 flex items-center gap-2 text-[1.3rem] font-semibold">{s.icon}{s.title}</h2>
          <div className="min-h-0 flex-1 overflow-y-auto">{s.body}</div>
          <div className="mt-4 flex items-center justify-between border-t border-line pt-3">
            <Button size="sm" variant="ghost" disabled={i === 0} onClick={() => setI(i - 1)}><ChevronLeft className="size-4" />{t("Zurück")}</Button>
            <span className="text-[0.714rem] text-subtle tabular-nums">{i + 1} / {sections.length}</span>
            <Button size="sm" variant="ghost" data-testid="pf-next" disabled={i === sections.length - 1} onClick={() => setI(i + 1)}>{t("Weiter")}<ChevronRight className="size-4" /></Button>
          </div>
        </Card>
      </div>
    </div>
  );
}
