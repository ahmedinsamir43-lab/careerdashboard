/**
 * Erstellt Dokumentinhalte deterministisch aus dem Master-Profil (ohne KI, ohne erfundene Angaben):
 * Es werden ausschließlich vorhandene Profilfelder übernommen; leere Felder entfallen.
 */
import type { Certificate, Education, Experience, Language, Profile, Project, Skill } from "@/lib/types";
import { DEFAULT_SETTINGS, type DocKind, type DocModel, type PmNode } from "./model";
import { CV_CLASSIC, LETTER_CLASSIC } from "./templates";

export interface ProfileData {
  profile: Profile;
  education: Education[];
  experience: Experience[];
  projects: Project[];
  certificates: Certificate[];
  skills: Skill[];
  languages: Language[];
}

type Lang = "de" | "en";

const L = {
  de: { since: "seit", today: "heute", profile: "Profil", exp: "Berufserfahrung", edu: "Ausbildung", proj: "Projekte", skills: "Kenntnisse", langs: "Sprachen", certs: "Zertifikate", grade: "Note", native: "Muttersprache", result: "Ergebnis", tech: "Technologien", interests: "Interessen" },
  en: { since: "since", today: "present", profile: "Profile", exp: "Professional Experience", edu: "Education", proj: "Projects", skills: "Skills", langs: "Languages", certs: "Certificates", grade: "Grade", native: "native", result: "Result", tech: "Technologies", interests: "Interests" },
};

const text = (t: string, marks?: PmNode["marks"]): PmNode => (marks ? { type: "text", text: t, marks } : { type: "text", text: t });
const p = (t: string): PmNode => (t.trim() ? { type: "paragraph", content: [text(t.trim())] } : { type: "paragraph" });
const h = (t: string): PmNode => ({ type: "heading", attrs: { level: 1 }, content: [text(t)] });
const inline = (t: string) => (t.trim() ? [text(t.trim())] : undefined);

function month(d: string | null): string {
  if (!d) return "";
  const [y, m] = d.split("-");
  return m ? `${m}/${y}` : y;
}

export function period(start: string | null, end: string | null, current: boolean, lang: Lang): string {
  const s = month(start);
  if (current) return s ? `${L[lang].since} ${s}` : L[lang].today;
  const e = month(end);
  if (s && e) return s === e ? s : `${s} – ${e}`;
  return s || e;
}

/** Zeilen einer Beschreibung: Zeilen mit „- “/„• “ werden zu Aufzählungen. */
function descriptionBlocks(desc: string): PmNode[] {
  const lines = desc.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
  const out: PmNode[] = [];
  let bullets: string[] = [];
  const flushBullets = () => {
    if (bullets.length) out.push({ type: "bulletList", content: bullets.map((b) => ({ type: "listItem", content: [p(b)] })) });
    bullets = [];
  };
  for (const l of lines) {
    const m = /^[-•*–]\s+(.*)$/.exec(l);
    if (m) bullets.push(m[1]);
    else {
      flushBullets();
      out.push(p(l));
    }
  }
  flushBullets();
  return out;
}

function entry(date: string, title: string, meta: string, body: PmNode[]): PmNode {
  const n = (type: string, t: string): PmNode => (inline(t) ? { type, content: inline(t) } : { type });
  return { type: "cvEntry", content: [n("cvDate", date), n("cvTitle", title), n("cvMeta", meta), ...body] };
}

const byOrder = <T extends { sort_order: number }>(a: T[]) => [...a].sort((x, y) => x.sort_order - y.sort_order);

export function cvContent(d: ProfileData, lang: Lang): PmNode {
  const t = L[lang];
  const blocks: PmNode[] = [];
  if (d.profile.summary.trim()) blocks.push(h(t.profile), ...descriptionBlocks(d.profile.summary));
  if (d.experience.length) {
    blocks.push(h(t.exp));
    for (const x of byOrder(d.experience)) {
      const body = descriptionBlocks(x.description);
      if (x.result.trim() && !x.description.includes(x.result.trim())) body.push(p(`${t.result}: ${x.result.trim()}`));
      blocks.push(entry(period(x.start_date, x.end_date, x.current, lang), x.title, [x.company, x.location].filter((s) => s.trim()).join(", "), body));
    }
  }
  if (d.education.length) {
    blocks.push(h(t.edu));
    for (const e of byOrder(d.education)) {
      const title = [e.degree, e.field].filter((s) => s.trim()).join(" – ");
      const meta = [e.institution, e.location].filter((s) => s.trim()).join(", ");
      const body = descriptionBlocks(e.description);
      if (e.grade.trim()) body.unshift(p(`${t.grade}: ${e.grade.trim()}`));
      blocks.push(entry(period(e.start_date, e.end_date, e.current, lang), title || e.institution, title ? meta : e.location, body));
    }
  }
  if (d.projects.length) {
    blocks.push(h(t.proj));
    for (const x of byOrder(d.projects)) {
      const body = descriptionBlocks([x.context, x.approach, x.result].filter((s) => s.trim()).join("\n"));
      if (x.technologies.trim()) body.push(p(`${t.tech}: ${x.technologies.trim()}`));
      blocks.push(entry(period(x.start_date, x.end_date, false, lang), x.name, x.role, body));
    }
  }
  if (d.skills.length) {
    blocks.push(h(t.skills));
    const groups = new Map<string, string[]>();
    const catLabel: Record<string, Record<Lang, string>> = {
      domain: { de: "Fachlich", en: "Domain" },
      technical: { de: "Technisch", en: "Technical" },
      method: { de: "Methoden", en: "Methods" },
      soft: { de: "Persönlich", en: "Soft skills" },
      other: { de: "Weitere", en: "Other" },
    };
    for (const s of byOrder(d.skills)) groups.set(s.category, [...(groups.get(s.category) ?? []), s.name]);
    for (const [cat, names] of groups) {
      blocks.push({ type: "paragraph", content: [text(`${catLabel[cat]?.[lang] ?? cat}: `, [{ type: "bold" }]), text(names.join(", "))] });
    }
  }
  if (d.languages.length) {
    blocks.push(h(t.langs));
    blocks.push(p(byOrder(d.languages).map((l) => `${l.language} (${l.level === "native" ? t.native : l.level})`).join(", ")));
  }
  if (d.certificates.length) {
    blocks.push(h(t.certs));
    blocks.push({
      type: "bulletList",
      content: byOrder(d.certificates).map((c) => ({
        type: "listItem",
        content: [p([c.name, c.issuer, month(c.issued_on)].filter((s) => s && s.trim()).join(", "))],
      })),
    });
  }
  if (d.profile.interests.trim()) blocks.push(h(t.interests), p(d.profile.interests));
  return { type: "doc", content: blocks.length ? blocks : [p("")] };
}

export function profileMeta(pr: Profile, kind: DocKind, lang: Lang): Record<string, string> {
  const name = [pr.first_name, pr.last_name].filter((s) => s.trim()).join(" ");
  const street = pr.street.trim();
  const city = [pr.postal_code, pr.city].filter((s) => s.trim()).join(" ");
  const strip = (u: string) => u.trim().replace(/^https?:\/\//, "").replace(/\/$/, "");
  const base: Record<string, string> = { name, email: pr.email.trim(), phone: pr.phone.trim(), language: lang };
  if (kind === "cover_letter" || kind === "motivation") {
    const today = new Date();
    const date = lang === "de"
      ? `${String(today.getDate()).padStart(2, "0")}.${String(today.getMonth() + 1).padStart(2, "0")}.${today.getFullYear()}`
      : today.toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" });
    return {
      ...base,
      address: [street, city].filter(Boolean).join("\n"),
      place: pr.city.trim(),
      date,
      recipient: "",
      subject: "",
      closing: lang === "de" ? "Mit freundlichen Grüßen" : "Kind regards",
    };
  }
  return {
    ...base,
    headline: pr.headline.trim(),
    address: [street, city].filter(Boolean).join(", "),
    website: strip(pr.website),
    linkedin: strip(pr.linkedin),
    github: strip(pr.github),
  };
}

/** Neues Dokumentmodell; Briefe erhalten nur Anrede-/Absatzgerüst ohne erfundene Inhalte. */
export function newModel(kind: DocKind, data: ProfileData | null, lang: Lang, company?: string, jobTitle?: string): DocModel {
  const isLetter = kind === "cover_letter" || kind === "motivation";
  const tpl = isLetter ? LETTER_CLASSIC : CV_CLASSIC;
  const meta = data ? profileMeta(data.profile, kind, lang) : { language: lang };
  let content: PmNode;
  if (isLetter) {
    if (company) meta.recipient = company;
    const subj = lang === "de" ? "Bewerbung als" : "Application for the position of";
    if (jobTitle) meta.subject = `${subj} ${jobTitle}`;
    content = { type: "doc", content: [p(lang === "de" ? "Sehr geehrte Damen und Herren," : "Dear Sir or Madam,"), p("")] };
  } else {
    content = data ? cvContent(data, lang) : { type: "doc", content: [p("")] };
  }
  return { version: 1, template: tpl.id, meta, settings: { ...DEFAULT_SETTINGS }, content, preambleOverride: null };
}
