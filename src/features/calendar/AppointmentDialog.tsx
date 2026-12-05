/** Termin anlegen/bearbeiten mit Live-Konfliktprüfung (inkl. Vorbereitungszeit). */
import { TriangleAlert } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "@/lib/api";
import type { Appointment, AppointmentKind, CalConflict } from "@/lib/types";
import { fmtDateTime } from "@/lib/domain/format";
import { useData } from "@/lib/useData";
import { mutate } from "@/store";
import { Button, ConfirmDeleteButton, Dialog, Field, Input, LabeledSwitch, Select, Textarea } from "@/components/ui";
import { KIND_LABELS } from "./cal";
import { t } from "@/lib/i18n";

const KINDS: AppointmentKind[] = ["interview", "deadline", "preparation", "reminder", "other"];
const PREP = [0, 15, 30, 60, 90, 120];
const REMIND = [null, 0, 10, 15, 30, 60, 120, 1440];

export interface AppointmentDraft {
  id?: number;
  application_id: number | null;
  title: string;
  kind: AppointmentKind;
  starts_at: string;
  ends_at: string;
  all_day: boolean;
  location: string;
  notes: string;
  prep_minutes: number;
  reminder_minutes: number | null;
}

export function emptyAppointment(p: Partial<AppointmentDraft> = {}): AppointmentDraft {
  return { application_id: null, title: "", kind: "interview", starts_at: "", ends_at: "", all_day: false, location: "", notes: "", prep_minutes: 0, reminder_minutes: 60, ...p };
}

export function fromAppointment(a: Appointment): AppointmentDraft {
  return {
    id: a.id, application_id: a.application_id, title: a.title, kind: a.kind, starts_at: a.starts_at.slice(0, 16), ends_at: a.ends_at?.slice(0, 16) ?? "",
    all_day: !!a.all_day, location: a.location, notes: a.notes, prep_minutes: a.prep_minutes ?? 0, reminder_minutes: a.reminder_minutes ?? null,
  };
}

export function useConflicts(d: Pick<AppointmentDraft, "starts_at" | "ends_at" | "prep_minutes" | "all_day" | "kind" | "id">) {
  const [conflicts, setConflicts] = useState<CalConflict[]>([]);
  useEffect(() => {
    if (!d.starts_at || d.all_day || d.kind === "deadline") {
      setConflicts([]);
      return;
    }
    const timer = setTimeout(() => {
      api.calendarConflicts(d.starts_at, d.ends_at || null, d.prep_minutes || null, d.id ?? null).then(setConflicts).catch(() => setConflicts([]));
    }, 250);
    return () => clearTimeout(timer);
  }, [d.starts_at, d.ends_at, d.prep_minutes, d.all_day, d.kind, d.id]);
  return conflicts;
}

export function ConflictList({ conflicts }: { conflicts: CalConflict[] }) {
  if (!conflicts.length) return null;
  return (
    <div className="rounded-lg border border-warning/40 bg-warning/10 px-3 py-2 text-[0.786rem]" data-testid="conflicts" role="status">
      <p className="flex items-center gap-1.5 font-medium text-warning"><TriangleAlert className="size-3.5" />{t("Terminkonflikt")}</p>
      <ul className="mt-1 space-y-0.5">
        {conflicts.map((c) => (
          <li key={c.id}>{c.title} · {fmtDateTime(c.starts_at)} – {c.reason}{c.source === "google" ? t(" (Google Kalender)") : ""}</li>
        ))}
      </ul>
    </div>
  );
}

export function AppointmentDialog({ open, initial, onClose }: { open: boolean; initial: AppointmentDraft; onClose: () => void }) {
  const [d, setD] = useState(initial);
  const [saving, setSaving] = useState(false);
  useEffect(() => setD(initial), [initial]);
  const apps = useData(() => api.applicationOverview(false), []);
  const conflicts = useConflicts(d);
  const endInvalid = !!d.ends_at && !!d.starts_at && d.ends_at <= d.starts_at;
  const valid = d.title.trim() && d.starts_at && !endInvalid;
  const set = (p: Partial<AppointmentDraft>) => setD((x) => ({ ...x, ...p }));

  const save = async () => {
    if (!valid) return;
    setSaving(true);
    const starts = d.all_day ? `${d.starts_at.slice(0, 10)}T00:00` : d.starts_at;
    const data = {
      application_id: d.application_id, title: d.title.trim(), kind: d.kind, starts_at: starts, ends_at: d.ends_at || null, all_day: d.all_day,
      location: d.location, notes: d.notes, prep_minutes: d.prep_minutes || null, reminder_minutes: d.reminder_minutes,
    };
    const r = await mutate(() => (d.id ? api.update("appointment", d.id, data) : api.create("appointment", data)), conflicts.length ? t("Gespeichert (trotz Konflikt)") : t("Termin gespeichert"));
    setSaving(false);
    if (r) onClose();
  };

  return (
    <Dialog open={open} onOpenChange={(o) => !o && onClose()} title={d.id ? t("Termin bearbeiten") : t("Neuer Termin")}
      footer={
        <>
          {d.id && <div className="mr-auto"><ConfirmDeleteButton onConfirm={() => void mutate(() => api.remove("appointment", d.id!), t("Termin gelöscht")).then(onClose)} /></div>}
          <Button variant="ghost" onClick={onClose}>{t("Abbrechen")}</Button>
          <Button variant="primary" loading={saving} disabled={!valid} onClick={() => void save()}>{t("Speichern")}</Button>
        </>
      }>
      <form className="grid grid-cols-2 gap-3" data-testid="appointment-dialog" onSubmit={(e) => { e.preventDefault(); void save(); }}>
        <Field label={t("Titel")} className="col-span-2">{(id) => <Input id={id} value={d.title} onChange={(e) => set({ title: e.target.value })} placeholder={t("z. B. Interview mit Fachbereich")} autoFocus />}</Field>
        <Field label={t("Art")}>
          {(id) => <Select id={id} value={d.kind} onChange={(e) => set({ kind: e.target.value as AppointmentKind })}>{KINDS.map((k) => <option key={k} value={k}>{KIND_LABELS[k]}</option>)}</Select>}
        </Field>
        <Field label={t("Bewerbung")}>
          {(id) => (
            <Select id={id} value={d.application_id ?? ""} onChange={(e) => set({ application_id: e.target.value ? Number(e.target.value) : null })}>
              <option value="">{t("– keine –")}</option>
              {apps.data?.map((a) => <option key={a.id} value={a.id}>{a.position} · {a.company_name}</option>)}
            </Select>
          )}
        </Field>
        <div className="col-span-2"><LabeledSwitch checked={d.all_day} onChange={(v) => set({ all_day: v })} label={t("Ganztägig")} /></div>
        <Field label={t("Beginn")}>
          {(id) => <Input id={id} type={d.all_day ? "date" : "datetime-local"} value={d.all_day ? d.starts_at.slice(0, 10) : d.starts_at} onChange={(e) => set({ starts_at: d.all_day ? `${e.target.value}T00:00` : e.target.value })} />}
        </Field>
        <Field label={t("Ende (optional)")} hint={endInvalid ? <span className="text-danger">{t("Ende muss nach Beginn liegen")}</span> : d.all_day ? undefined : t("ohne Ende: 60 Minuten")}>
          {(id) => <Input id={id} type={d.all_day ? "date" : "datetime-local"} value={d.all_day ? d.ends_at.slice(0, 10) : d.ends_at} onChange={(e) => set({ ends_at: d.all_day && e.target.value ? `${e.target.value}T00:00` : e.target.value })} />}
        </Field>
        <Field label={t("Vorbereitungszeit")} hint={t("wird bei der Konfliktprüfung berücksichtigt")}>
          {(id) => <Select id={id} value={d.prep_minutes} onChange={(e) => set({ prep_minutes: Number(e.target.value) })}>{PREP.map((m) => <option key={m} value={m}>{m ? t("{n} Min. vorher", { n: m }) : t("keine")}</option>)}</Select>}
        </Field>
        <Field label={t("Erinnerung")} hint={t("In-App, solange CAREER OS geöffnet ist")}>
          {(id) => (
            <Select id={id} value={d.reminder_minutes ?? ""} onChange={(e) => set({ reminder_minutes: e.target.value === "" ? null : Number(e.target.value) })}>
              {REMIND.map((m) => <option key={String(m)} value={m ?? ""}>{m == null ? t("keine") : m === 0 ? t("zu Beginn") : m >= 1440 ? t("1 Tag vorher") : t("{n} Min. vorher", { n: m })}</option>)}
            </Select>
          )}
        </Field>
        <Field label={t("Ort / Link")} className="col-span-2">{(id) => <Input id={id} value={d.location} onChange={(e) => set({ location: e.target.value })} placeholder={t("Adresse oder Videokonferenz")} />}</Field>
        <Field label={t("Notizen")} className="col-span-2">{(id) => <Textarea id={id} rows={3} value={d.notes} onChange={(e) => set({ notes: e.target.value })} />}</Field>
        <div className="col-span-2"><ConflictList conflicts={conflicts} /></div>
      </form>
    </Dialog>
  );
}
