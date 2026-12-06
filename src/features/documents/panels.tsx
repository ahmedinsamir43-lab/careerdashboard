import { useMemo, useState } from "react";
import { diffLines } from "diff";
import { AlertTriangle, CheckCircle2, FileText, ImagePlus, RotateCcw, Save, Trash2, XCircle } from "lucide-react";
import { Badge, Button, Field, Input, Select, Textarea, cn } from "@/components/ui";
import type { AssetInfo, CompileResult, DocumentVersion } from "@/lib/types";
import { fmtDateTime } from "@/lib/domain/format";
import { t } from "@/lib/i18n";
import type { DocModel, DocSettings } from "./model";
import type { TemplateDef } from "./templates";

const sizeLabel = (n: number) => (n > 1024 * 1024 ? `${(n / 1024 / 1024).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`);

export function MetaPanel({ model, template, onMeta, onPhoto, onRemovePhoto }: {
  model: DocModel;
  template: TemplateDef;
  onMeta: (key: string, value: string) => void;
  onPhoto: () => void;
  onRemovePhoto: () => void;
}) {
  if (!template.fields.length) {
    return (
      <p className="text-[0.857rem] text-muted">
        {t("Diese importierte Vorlage bestimmt Kopf- und Fußbereich selbst. Bearbeite sie direkt im Dokument (LaTeX-Blöcke) oder im Source-Modus.")}
      </p>
    );
  }
  const isCv = template.id === "builtin:cv-classic";
  return (
    <div className="flex flex-col gap-3">
      {template.fields.map((f) => (
        <Field key={f.key} label={f.label}>
          {(id) =>
            f.multiline ? (
              <Textarea id={id} rows={4} value={model.meta[f.key] ?? ""} placeholder={f.placeholder} onChange={(e) => onMeta(f.key, e.target.value)} />
            ) : (
              <Input id={id} value={model.meta[f.key] ?? ""} placeholder={f.placeholder} onChange={(e) => onMeta(f.key, e.target.value)} />
            )
          }
        </Field>
      ))}
      <Field label={t("Dokumentsprache")} hint={t("Steuert Silbentrennung (babel) und Rechtschreibprüfung.")}>
        {(id) => (
          <Select id={id} value={model.meta.language ?? "de"} onChange={(e) => onMeta("language", e.target.value)}>
            <option value="de">{t("Deutsch")}</option>
            <option value="en">{t("Englisch")}</option>
          </Select>
        )}
      </Field>
      {isCv && (
        <div className="flex flex-col gap-2">
          <span className="text-[0.786rem] font-medium text-muted">{t("Bewerbungsfoto")}</span>
          <div className="flex gap-2">
            <Button size="sm" onClick={onPhoto}><ImagePlus className="size-4" /> {model.settings.photo ? t("Foto ersetzen") : t("Foto hinzufügen")}</Button>
            {model.settings.photo && <Button size="sm" variant="ghost" onClick={onRemovePhoto}>{t("Entfernen")}</Button>}
          </div>
          <p className="text-[0.75rem] text-subtle">{t("PNG oder JPEG, max. 5 MB. Wird nur lokal gespeichert.")}</p>
        </div>
      )}
    </div>
  );
}

export function LayoutPanel({ settings, template, onChange, hasOverride, onResetOverride, engines }: {
  settings: DocSettings;
  template: TemplateDef;
  onChange: (patch: Partial<DocSettings>) => void;
  hasOverride: boolean;
  onResetOverride: () => void;
  engines: string[];
}) {
  const num = (k: keyof DocSettings, min: number, max: number, step = 1) => (id: string) => (
    <Input
      id={id}
      type="number"
      min={min}
      max={max}
      step={step}
      value={Number(settings[k])}
      onChange={(e) => {
        const v = Number(e.target.value);
        if (Number.isFinite(v)) onChange({ [k]: Math.min(max, Math.max(min, v)) } as Partial<DocSettings>);
      }}
    />
  );
  return (
    <div className="flex flex-col gap-3">
      {hasOverride && (
        <div className="rounded-lg border border-warning/40 bg-warning/10 p-3 text-[0.857rem]">
          <p className="flex items-center gap-1.5 font-medium text-warning"><AlertTriangle className="size-4" /> {t("Eigene Präambel aktiv")}</p>
          <p className="mt-1 text-muted">{t("Die Präambel wurde im Source-Modus geändert. Layout-Einstellungen wirken erst nach dem Zurücksetzen.")}</p>
          <Button size="sm" className="mt-2" onClick={onResetOverride}>{t("Auf Vorlage zurücksetzen")}</Button>
        </div>
      )}
      {!template.usesSettings && (
        <p className="text-[0.857rem] text-muted">{t("Bei importierten Vorlagen bestimmt die Vorlage Schrift, Ränder und Abstände. Nur der Compiler ist wählbar.")}</p>
      )}
      <Field label={t("Compiler")}>
        {(id) => (
          <Select id={id} value={template.engineFixed ?? settings.engine} disabled={!!template.engineFixed} onChange={(e) => onChange({ engine: e.target.value as DocSettings["engine"] })}>
            {(["pdflatex", "xelatex", "lualatex"] as const).map((e) => (
              <option key={e} value={e}>{e}{engines.length && !engines.includes(e) ? t(" (nicht gefunden)") : ""}</option>
            ))}
          </Select>
        )}
      </Field>
      {template.usesSettings && (
        <>
          <div className="grid grid-cols-2 gap-3">
            <Field label={t("Schrift")}>
              {(id) => (
                <Select id={id} value={settings.fontFamily} onChange={(e) => onChange({ fontFamily: e.target.value as DocSettings["fontFamily"] })}>
                  <option value="lmodern">Latin Modern (Serif)</option>
                  <option value="termes">TeX Gyre Termes (Serif)</option>
                  <option value="heros">TeX Gyre Heros (Sans)</option>
                </Select>
              )}
            </Field>
            <Field label={t("Grundschrift")}>
              {(id) => (
                <Select id={id} value={settings.fontSize} onChange={(e) => onChange({ fontSize: Number(e.target.value) as DocSettings["fontSize"] })}>
                  <option value={10}>10 pt</option>
                  <option value={11}>11 pt</option>
                  <option value={12}>12 pt</option>
                </Select>
              )}
            </Field>
          </div>
          <div className="grid grid-cols-2 gap-3">
            <Field label={t("Rand oben (mm)")}>{num("marginTop", 5, 50)}</Field>
            <Field label={t("Rand unten (mm)")}>{num("marginBottom", 5, 50)}</Field>
            <Field label={t("Rand links (mm)")}>{num("marginLeft", 5, 50)}</Field>
            <Field label={t("Rand rechts (mm)")}>{num("marginRight", 5, 50)}</Field>
            <Field label={t("Zeilenabstand")}>{num("lineSpacing", 1, 2, 0.05)}</Field>
            <Field label={t("Absatzabstand (pt)")}>{num("paragraphSpacing", 0, 24)}</Field>
          </div>
          <Field label={t("Akzentfarbe")}>
            {(id) => (
              <div className="flex items-center gap-2">
                <input id={id} type="color" value={`#${settings.accent}`} onChange={(e) => onChange({ accent: e.target.value.slice(1).toUpperCase() })}
                  className="h-9 w-12 cursor-pointer rounded-md border border-line bg-transparent" aria-label={t("Akzentfarbe wählen")} />
                <span className="font-mono text-[0.857rem] text-muted">#{settings.accent}</span>
              </div>
            )}
          </Field>
        </>
      )}
    </div>
  );
}

export function FilesPanel({ assets, onUpload, onDelete, onOpen, mainActive }: {
  assets: AssetInfo[];
  onUpload: () => void;
  onDelete: (a: AssetInfo) => void;
  onOpen?: (a: AssetInfo | null) => void;
  mainActive?: boolean;
}) {
  const textual = (a: AssetInfo) => /\.(tex|cls|sty|bib|bst|txt|cfg|def|md)$/i.test(a.name);
  return (
    <div className="flex flex-col gap-2">
      <ul className="flex flex-col gap-0.5 text-[0.857rem]" aria-label={t("Projektdateien")}>
        {onOpen && (
          <li>
            <button type="button" onClick={() => onOpen(null)} className={cn("flex w-full items-center gap-2 rounded-md px-2 py-1 text-left hover:bg-hover", mainActive && "bg-primary/10 text-primary")}>
              <FileText className="size-4" /> main.tex <span className="ml-auto text-[0.714rem] text-subtle">{t("Hauptdatei")}</span>
            </button>
          </li>
        )}
        {assets.map((a) => (
          <li key={a.id} className="group flex items-center gap-1">
            <button type="button" disabled={!onOpen || !textual(a)} onClick={() => onOpen?.(a)}
              className="flex min-w-0 flex-1 items-center gap-2 rounded-md px-2 py-1 text-left hover:bg-hover disabled:cursor-default disabled:hover:bg-transparent">
              <FileText className="size-4 shrink-0 text-subtle" />
              <span className="truncate">{a.name}</span>
              <span className="ml-auto shrink-0 text-[0.714rem] text-subtle">{sizeLabel(a.size)}</span>
            </button>
            <Button variant="ghost" size="icon" aria-label={t("{name} löschen", { name: a.name })} className="opacity-0 group-hover:opacity-100 focus:opacity-100" onClick={() => onDelete(a)}>
              <Trash2 className="size-3.5" />
            </Button>
          </li>
        ))}
        {!assets.length && !onOpen && <li className="text-subtle">{t("Keine Dateien")}</li>}
      </ul>
      <Button size="sm" onClick={onUpload}><ImagePlus className="size-4" /> {t("Bild hochladen")}</Button>
    </div>
  );
}

export function VersionsPanel({ versions, currentLatex, onSave, onRestore }: {
  versions: DocumentVersion[];
  currentLatex: string;
  onSave: (label: string) => void;
  onRestore: (v: DocumentVersion) => void;
}) {
  const [label, setLabel] = useState("");
  const [selected, setSelected] = useState<number | null>(null);
  const sel = versions.find((v) => v.id === selected);
  const diff = useMemo(() => (sel ? diffLines(sel.latex, currentLatex) : []), [sel, currentLatex]);
  const changes = diff.filter((d) => d.added || d.removed).reduce((n, d) => n + (d.count ?? 0), 0);
  return (
    <div className="flex flex-col gap-3">
      <form className="flex gap-2" onSubmit={(e) => { e.preventDefault(); onSave(label.trim()); setLabel(""); }}>
        <Input value={label} onChange={(e) => setLabel(e.target.value)} placeholder={t("Bezeichnung (optional)")} aria-label={t("Versionsbezeichnung")} />
        <Button type="submit" size="sm" className="h-9 shrink-0"><Save className="size-4" /> {t("Speichern")}</Button>
      </form>
      <ul className="flex flex-col gap-1" aria-label={t("Versionen")}>
        {versions.map((v) => (
          <li key={v.id}>
            <button type="button" onClick={() => setSelected(selected === v.id ? null : v.id)}
              className={cn("flex w-full flex-col rounded-lg border border-line px-3 py-2 text-left text-[0.857rem] hover:bg-hover", selected === v.id && "border-primary/60 bg-primary/5")}>
              <span className="font-medium">{v.label || t("Version")}</span>
              <span className="text-[0.75rem] text-subtle">{fmtDateTime(v.created_at)}</span>
            </button>
          </li>
        ))}
        {!versions.length && <li className="text-[0.857rem] text-subtle">{t("Noch keine Versionen. Beim Export und vor Wiederherstellungen wird automatisch eine Version gespeichert.")}</li>}
      </ul>
      {sel && (
        <div className="flex flex-col gap-2">
          <div className="flex items-center justify-between">
            <span className="text-[0.786rem] text-muted">{changes ? t("{n} geänderte Zeilen gegenüber jetzt", { n: changes }) : t("Identisch mit dem aktuellen Stand")}</span>
            <Button size="sm" onClick={() => onRestore(sel)} disabled={!changes}><RotateCcw className="size-4" /> {t("Wiederherstellen")}</Button>
          </div>
          <pre className="max-h-80 overflow-auto rounded-lg border border-line bg-bg/60 p-2 font-mono text-[0.714rem] leading-relaxed" aria-label={t("Unterschiede")}>
            {diff.map((d, i) =>
              d.added || d.removed ? (
                <span key={i} className={d.added ? "block bg-success/15 text-success" : "block bg-danger/15 text-danger line-through decoration-danger/40"}>
                  {d.value.replace(/\n$/, "").split("\n").map((l) => `${d.added ? "+ " : "- "}${l}`).join("\n")}
                </span>
              ) : (
                <span key={i} className="block text-subtle">{d.count && d.count > 4 ? `  … ${t("{n} unveränderte Zeilen", { n: d.count })} …` : d.value.replace(/\n$/, "").split("\n").map((l) => `  ${l}`).join("\n")}</span>
              ),
            )}
          </pre>
          <p className="text-[0.714rem] text-subtle">{t("Grün: aktueller Stand · Rot: in der gewählten Version")}</p>
        </div>
      )}
    </div>
  );
}

export function LogPanel({ result, onGoto }: { result: CompileResult | null; onGoto: (line: number) => void }) {
  const [showLog, setShowLog] = useState(false);
  if (!result) return <p className="text-[0.857rem] text-subtle">{t("Noch nicht kompiliert.")}</p>;
  return (
    <div className="flex flex-col gap-2 text-[0.857rem]">
      <div className="flex items-center gap-2">
        {result.ok ? <CheckCircle2 className="size-4 text-success" /> : <XCircle className="size-4 text-danger" />}
        <span className="font-medium">
          {result.cancelled ? t("Abgebrochen") : result.timed_out ? t("Zeitüberschreitung") : result.ok ? t("Erfolgreich kompiliert") : t("Fehler beim Kompilieren")}
        </span>
        <Badge className="ml-auto">{result.engine} · {(result.duration_ms / 1000).toFixed(1)} s</Badge>
      </div>
      {result.errors.length > 0 && (
        <ul className="flex flex-col gap-1">
          {result.errors.map((e, i) => (
            <li key={i}>
              <button type="button" onClick={() => e.line && onGoto(e.line)} disabled={!e.line}
                className="w-full rounded-md border border-danger/30 bg-danger/10 px-2 py-1 text-left font-mono text-[0.75rem] text-danger hover:bg-danger/15 disabled:cursor-default">
                {e.line ? t("Zeile {n}: ", { n: e.line }) : ""}{e.message}
              </button>
            </li>
          ))}
        </ul>
      )}
      <button type="button" className="self-start text-[0.786rem] text-primary hover:underline" onClick={() => setShowLog(!showLog)}>
        {showLog ? t("Protokoll ausblenden") : t("Vollständiges Protokoll anzeigen")}
      </button>
      {showLog && <pre className="max-h-96 overflow-auto rounded-lg border border-line bg-bg/60 p-2 font-mono text-[0.714rem] whitespace-pre-wrap">{result.log || t("(leer)")}</pre>}
    </div>
  );
}
