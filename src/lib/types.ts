export type Status =
  | "draft"
  | "applied"
  | "screening"
  | "interview"
  | "second_interview"
  | "offer"
  | "accepted"
  | "rejected"
  | "withdrawn";

export type RemoteType = "onsite" | "hybrid" | "remote";

export interface ApplicationOverview {
  id: number;
  company_id: number;
  company_name: string;
  position: string;
  location: string;
  remote_type: RemoteType;
  employment_type: string;
  career_level: string;
  source: string;
  job_url: string;
  salary_min: number | null;
  salary_max: number | null;
  salary_currency: string;
  status: Status;
  sort_order: number;
  priority: 1 | 2 | 3;
  match_score: number | null;
  applied_on: string | null;
  deadline: string | null;
  contact_name: string;
  contact_email: string;
  archived: boolean;
  created_at: string;
  updated_at: string;
  has_job_description: boolean;
  open_tasks: number;
  total_tasks: number;
  notes_count: number;
  documents_count: number;
  next_appointment: string | null;
  status_changed_at: string | null;
}

export interface ApplicationDetail extends ApplicationOverview {
  job_description: string;
  notes: string;
  contact_phone: string;
}

/** Felder, die beim Anlegen/Bearbeiten einer Bewerbung übergeben werden dürfen. */
export interface ApplicationInput {
  company_name?: string;
  position?: string;
  location?: string;
  remote_type?: RemoteType;
  employment_type?: string;
  career_level?: string;
  source?: string;
  job_url?: string;
  job_description?: string;
  salary_min?: number | null;
  salary_max?: number | null;
  salary_currency?: string;
  priority?: number;
  match_score?: number | null;
  applied_on?: string | null;
  deadline?: string | null;
  contact_name?: string;
  contact_email?: string;
  contact_phone?: string;
  notes?: string;
  status?: Status;
}

export interface StatusHistoryEntry {
  id: number;
  application_id: number;
  from_status: Status | null;
  to_status: Status;
  changed_at: string;
  source: "manual" | "rule" | "workflow" | "import";
  note: string;
}

export interface Task {
  id: number;
  application_id: number | null;
  title: string;
  description: string;
  due_on: string | null;
  priority: number;
  done: boolean;
  done_at: string | null;
  created_at: string;
  updated_at: string;
}

export type AppointmentKind = "interview" | "deadline" | "preparation" | "reminder" | "other";

export interface Appointment {
  id: number;
  application_id: number | null;
  title: string;
  kind: AppointmentKind;
  starts_at: string;
  ends_at: string | null;
  location: string;
  notes: string;
  created_at: string;
  updated_at: string;
}

export interface Note {
  id: number;
  application_id: number;
  body: string;
  created_at: string;
  updated_at: string;
}

export interface Company {
  id: number;
  name: string;
  website: string;
  industry: string;
  size: string;
  location: string;
  description: string;
  notes: string;
}

export interface Profile {
  id: 1;
  first_name: string;
  last_name: string;
  headline: string;
  email: string;
  phone: string;
  street: string;
  postal_code: string;
  city: string;
  country: string;
  birth_date: string | null;
  website: string;
  linkedin: string;
  github: string;
  summary: string;
  career_goals: string;
  interests: string;
  salary_min: number | null;
  salary_max: number | null;
  salary_currency: string;
  preferred_regions: string;
  remote_preference: "any" | RemoteType;
  updated_at: string;
}

interface Sortable {
  id: number;
  sort_order: number;
}

export interface Education extends Sortable {
  institution: string;
  degree: string;
  field: string;
  location: string;
  start_date: string | null;
  end_date: string | null;
  current: boolean;
  grade: string;
  description: string;
}

export interface Experience extends Sortable {
  company: string;
  title: string;
  location: string;
  employment_type: string;
  start_date: string | null;
  end_date: string | null;
  current: boolean;
  description: string;
  problem: string;
  task: string;
  approach: string;
  methods: string;
  technologies: string;
  result: string;
  impact: string;
}

export interface Project extends Sortable {
  name: string;
  role: string;
  context: string;
  start_date: string | null;
  end_date: string | null;
  problem: string;
  approach: string;
  methods: string;
  technologies: string;
  result: string;
  impact: string;
  url: string;
}

export interface Certificate extends Sortable {
  name: string;
  issuer: string;
  issued_on: string | null;
  expires_on: string | null;
  url: string;
}

export type SkillCategory = "domain" | "technical" | "soft" | "method" | "other";

export interface Skill extends Sortable {
  name: string;
  category: SkillCategory;
  level: number;
  years: number | null;
  keywords: string;
}

export type CefrLevel = "A1" | "A2" | "B1" | "B2" | "C1" | "C2" | "native";

export interface Language extends Sortable {
  language: string;
  level: CefrLevel;
}

export type DocumentKind = "cv" | "cover_letter" | "motivation" | "project_profile";

export interface DocumentRow {
  id: number;
  title: string;
  kind: DocumentKind;
  application_id: number | null;
  is_master: boolean;
  parent_id: number | null;
  mode: "visual" | "latex";
  model: string;
  latex_source: string;
  trusted: boolean;
  last_compiled_at: string | null;
  last_compile_ok: boolean | null;
  created_at: string;
  updated_at: string;
}

export interface DocumentVersion {
  id: number;
  document_id: number;
  label: string;
  model: string;
  latex: string;
  created_at: string;
}

export interface TemplateRecord {
  id: number;
  name: string;
  kind: DocumentKind | "any";
  engine: "pdflatex" | "xelatex" | "lualatex";
  preamble: string;
  mapping: string;
  notes: string;
  created_at: string;
}

export interface AssetInfo {
  id: number;
  document_id: number;
  name: string;
  mime: string;
  size: number;
}

export interface CompileError {
  line: number | null;
  message: string;
}

export interface CompileResult {
  ok: boolean;
  cancelled: boolean;
  timed_out: boolean;
  engine: string;
  duration_ms: number;
  errors: CompileError[];
  log: string;
  pdf_size: number | null;
}

export interface EntityMap {
  document: DocumentRow;
  document_version: DocumentVersion;
  template: TemplateRecord;
  profile: Profile;
  education: Education;
  experience: Experience;
  project: Project;
  certificate: Certificate;
  skill: Skill;
  language: Language;
  company: Company;
  status_history: StatusHistoryEntry;
  note: Note;
  task: Task;
  appointment: Appointment;
}

export type EntityName = keyof EntityMap;

export interface SystemStats {
  total_memory: number;
  used_memory: number;
  available_memory: number;
  cpu_usage: number;
  cpu_count: number;
  app_memory: number;
  db_size: number;
  disk_free: number | null;
  disk_total: number | null;
}

export interface OllamaStatus {
  reachable: boolean;
  version: string | null;
  models: { name: string; size: number }[];
  error: string | null;
}

export interface CheckItem {
  id: string;
  label: string;
  status: "ok" | "warn" | "missing";
  detail: string;
  required: boolean;
  help_url: string | null;
}

export interface EnvironmentReport {
  items: CheckItem[];
  os: string;
  app_version: string;
  data_dir: string;
  db_path: string | null;
  schema_version: number;
}

export interface BackendError {
  code: string;
  message: string;
}
