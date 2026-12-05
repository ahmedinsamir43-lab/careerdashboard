import { useEffect, useState } from "react";
import type { ApplicationInput, Status } from "@/lib/types";
import { STATUSES, REMOTE_LABELS, PRIORITY_LABELS } from "@/lib/domain/status";
import { api } from "@/lib/api";
import { mutate, useApp } from "@/store";
import { Button, Dialog, Field, Input, Select, Textarea } from "@/components/ui";

export type FormState = Required<Omit<ApplicationInput, "match_score" | "salary_min" | "salary_max" | "applied_on" | "deadline" | "priority" | "status">> & {
  salary_min: string;
  salary_max: string;
  applied_on: string;
  deadline: string;
  priority: string;
};

export const EMPTY_FORM: FormState = {
  company_name: "", position: "", location: "", remote_type: "onsite", employment_type: "", career_level: "", source: "",
  job_url: "", job_description: "", salary_min: "", salary_max: "", salary_currency: "EUR", priority: "2", applied_on: "",
  deadline: "", contact_name: "", contact_email: "", contact_phone: "", notes: "",
};

export function validateForm(f: FormState): Record<string, string> {
  const e: Record<string, string> = {};
  if (!f.company_name.trim()) e.company_name = "Unternehmen ist erforderlich";
  if (!f.position.trim()) e.position = "Stellenbezeichnung ist erforderlich";
  if (f.job_url && !/^https?:\/\/\S+$/i.test(f.job_url.trim())) e.job_url = "Nur http(s)-Links";
  if (f.contact_email && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(f.contact_email.trim())) e.contact_email = "Ungültige E-Mail-Adresse";
  for (const k of ["salary_min", "salary_max"] as const) {
    if (f[k] && !/^\d{1,9}$/.test(f[k].replace(/[.\s]/g, ""))) e[k] = "Nur ganze Zahlen";
  }
  if (!e.salary_min && !e.salary_max && f.salary_min && f.salary_max && Number(f.salary_min.replace(/[.\s]/g, "")) > Number(f.salary_max.replace(/[.\s]/g, ""))) {
    e.salary_max = "Maximum kleiner als Minimum";
  }
  return e;
}

export function formToInput(f: FormState): ApplicationInput {
  const num = (s: string) => (s.trim() ? Number(s.replace(/[.\s]/g, "")) : null);
  return {
    ...f,
    company_name: f.company_name.trim(),
    position: f.position.trim(),
    job_url: f.job_url.trim(),
    contact_email: f.contact_email.trim(),
    salary_min: num(f.salary_min),
    salary_max: num(f.salary_max),
    priority: Number(f.priority),
    applied_on: f.applied_on || null,
    deadline: f.deadline || null,
  };
}

export function ApplicationFields({ form, set, errors, compact }: { form: FormState; set: (p: Partial<FormState>) => void; errors: Record<string, string>; compact?: boolean }) {
  const bind = (k: keyof FormState) => ({
    value: form[k],
    onChange: (e: { target: { value: string } }) => set({ [k]: e.target.value } as Partial<FormState>),
    "aria-invalid": errors[k] ? true : undefined,
  });
  const err = (k: string) => errors[k] && <span className="text-danger">{errors[k]}</span>;
  return (
    <div className="grid grid-cols-2 gap-x-4 gap-y-3.5">
      <Field label="Unternehmen *" hint={err("company_name")}>{(id) => <Input id={id} {...bind("company_name")} placeholder="z. B. Arvato" autoFocus={!compact} />}</Field>
      <Field label="Stelle *" hint={err("position")}>{(id) => <Input id={id} {...bind("position")} placeholder="z. B. Process Analyst" />}</Field>
      <Field label="Standort / Region">{(id) => <Input id={id} {...bind("location")} placeholder="z. B. Gütersloh" />}</Field>
      <Field label="Arbeitsmodell">
        {(id) => (
          <Select id={id} {...bind("remote_type")}>
            {Object.entries(REMOTE_LABELS).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
          </Select>
        )}
      </Field>
      <Field label="Anstellungsart">{(id) => <Input id={id} {...bind("employment_type")} placeholder="Vollzeit, Werkstudent, Praktikum …" />}</Field>
      <Field label="Karrierestufe">{(id) => <Input id={id} {...bind("career_level")} placeholder="Junior, Professional …" />}</Field>
      <Field label="Link zur Stellenanzeige" hint={err("job_url")}>{(id) => <Input id={id} {...bind("job_url")} placeholder="https://…" type="url" />}</Field>
      <Field label="Quelle">{(id) => <Input id={id} {...bind("source")} placeholder="Karriereseite, StepStone, Empfehlung …" />}</Field>
      <Field label="Bewerbungsfrist">{(id) => <Input id={id} type="date" {...bind("deadline")} />}</Field>
      <Field label="Priorität">
        {(id) => (
          <Select id={id} {...bind("priority")}>
            {[1, 2, 3].map((p) => <option key={p} value={p}>{PRIORITY_LABELS[p]}</option>)}
          </Select>
        )}
      </Field>
      <Field label="Gehalt min. (€/Jahr)" hint={err("salary_min")}>{(id) => <Input id={id} inputMode="numeric" {...bind("salary_min")} />}</Field>
      <Field label="Gehalt max. (€/Jahr)" hint={err("salary_max")}>{(id) => <Input id={id} inputMode="numeric" {...bind("salary_max")} />}</Field>
      {!compact && (
        <>
          <Field label="Ansprechperson">{(id) => <Input id={id} {...bind("contact_name")} />}</Field>
          <Field label="E-Mail Ansprechperson" hint={err("contact_email")}>{(id) => <Input id={id} type="email" {...bind("contact_email")} />}</Field>
        </>
      )}
      {compact && (
        <>
          <Field label="Bewerbungsdatum" hint="Wird beim ersten Statuswechsel aus „Entwurf“ automatisch gesetzt.">{(id) => <Input id={id} type="date" {...bind("applied_on")} />}</Field>
          <div />
          <Field label="Ansprechperson">{(id) => <Input id={id} {...bind("contact_name")} />}</Field>
          <Field label="Telefon">{(id) => <Input id={id} {...bind("contact_phone")} />}</Field>
          <Field label="E-Mail Ansprechperson" hint={err("contact_email")} className="col-span-2">{(id) => <Input id={id} type="email" {...bind("contact_email")} />}</Field>
        </>
      )}
    </div>
  );
}

export function NewApplicationDialog() {
  const open = useApp((s) => s.newApplicationOpen);
  const initialStatus = useApp((s) => s.newApplicationStatus);
  const setOpen = useApp((s) => s.setNewApplicationOpen);
  const openDetail = useApp((s) => s.openDetail);
  const navigate = useApp((s) => s.navigate);
  const [form, setForm] = useState<FormState>(EMPTY_FORM);
  const [status, setStatus] = useState<Status>("draft");
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (open) {
      setForm(EMPTY_FORM);
      setErrors({});
      setStatus(initialStatus);
    }
  }, [open, initialStatus]);

  const submit = async () => {
    const e = validateForm(form);
    setErrors(e);
    if (Object.keys(e).length) return;
    setSaving(true);
    const created = await mutate(() => api.applicationCreate({ ...formToInput(form), status }), "Bewerbung angelegt");
    setSaving(false);
    if (created) {
      setOpen(false);
      navigate("applications");
      openDetail(created.id);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(o) => setOpen(o)} title="Neue Bewerbung" description="Pflichtfelder: Unternehmen und Stelle. Alles Weitere kann später ergänzt werden." className="w-[min(760px,94vw)]"
      footer={
        <>
          <Button variant="ghost" onClick={() => setOpen(false)}>Abbrechen</Button>
          <Button variant="primary" loading={saving} onClick={submit}>Anlegen</Button>
        </>
      }>
      <form onSubmit={(e) => { e.preventDefault(); void submit(); }} className="space-y-4">
        <ApplicationFields form={form} set={(p) => setForm((f) => ({ ...f, ...p }))} errors={errors} />
        <Field label="Status">
          {(id) => (
            <Select id={id} value={status} onChange={(e) => setStatus(e.target.value as Status)}>
              {STATUSES.map((s) => <option key={s.id} value={s.id}>{s.label}</option>)}
            </Select>
          )}
        </Field>
        <Field label="Stellenanzeige (Text)" hint="Eingefügter Text wird lokal gespeichert und ist im Bewerbungsdetail Grundlage für Matching und Job Analyst.">
          {(id) => <Textarea id={id} rows={6} value={form.job_description} onChange={(e) => setForm((f) => ({ ...f, job_description: e.target.value }))} placeholder="Text der Stellenanzeige hier einfügen …" />}
        </Field>
        <button type="submit" className="hidden" />
      </form>
    </Dialog>
  );
}
