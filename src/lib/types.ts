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
  /** Gespräch (oder weiter) laut Statushistorie erreicht */
  reached_interview: boolean;
  reached_second_interview: boolean;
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
  /** Herkunft: lokal, aus E-Mail, ICS-Import oder Google Kalender (dann schreibgeschützt) */
  source?: "local" | "email" | "ics" | "google";
  all_day?: boolean;
  prep_minutes?: number | null;
  reminder_minutes?: number | null;
  email_id?: number | null;
  read_only?: boolean;
  google_event_id?: string;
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
  search_profile: SearchProfile;
  watchlist: WatchEntry;
  job: JobRow;
  interview_question: IvQuestion;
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

// ----------------------------------------------------------------------------- Job Discovery

export type RemotePref = "any" | "onsite" | "hybrid" | "remote";
export type JobState = "new" | "seen" | "favorite" | "dismissed" | "applied" | "expired";
export type SourceAccess = "automated" | "import_only" | "import";

export interface SearchProfile {
  id: number;
  name: string;
  /** JSON-Liste */
  titles: string;
  keywords: string;
  /** JSON-Liste */
  regions: string;
  radius_km: number;
  remote: RemotePref;
  salary_min: number | null;
  industries: string;
  career_level: "" | "student" | "entry" | "professional" | "senior" | "lead";
  /** JSON-Liste */
  employment_types: string;
  exclude_keywords: string;
  exclude_companies: string;
  /** JSON-Liste von Quellen-Keys */
  sources: string;
  schedule: "manual" | "daily" | "weekly";
  enabled: boolean;
  last_run_at: string | null;
  created_at: string;
  updated_at: string;
}

export interface WatchEntry {
  id: number;
  name: string;
  company_id: number | null;
  ats: "url" | "greenhouse" | "lever" | "personio" | "smartrecruiters";
  ats_token: string;
  careers_url: string;
  notes: string;
  enabled: boolean;
  last_checked_at: string | null;
  last_status: string;
  created_at: string;
  updated_at: string;
}

export interface ScoreComponent {
  key: string;
  label: string;
  points: number;
  max: number;
  evaluated: boolean;
  reason: string;
}

export interface ScoreDetails {
  total?: number | null;
  components?: ScoreComponent[];
  matched_skills?: string[];
  gaps?: string[];
  method?: string;
}

export interface JobRow {
  id: number;
  source: string;
  url: string;
  title: string;
  company: string;
  location: string;
  remote_type: "" | RemoteType;
  employment_type: string;
  salary_min: number | null;
  salary_max: number | null;
  salary_text: string;
  published_at: string | null;
  valid_through: string | null;
  completeness: "full" | "partial";
  state: JobState;
  score: number | null;
  score_details: ScoreDetails;
  application_id: number | null;
  profile_id: number | null;
  first_seen_at: string;
  last_seen_at: string;
  /** "quelle|url" je Zeile (Dubletten aus anderen Quellen) */
  also_on?: string | null;
}

export interface JobDetail extends JobRow {
  external_id: string;
  description: string;
  tasks: string;
  requirements: string;
  duplicates: { id: number; source: string; url: string; title: string; company: string; location: string; first_seen_at: string }[];
}

export interface JobSource {
  key: string;
  name: string;
  kind: string;
  access: SourceAccess;
  verified: boolean;
  note: string;
  assist_url: string | null;
  enabled: boolean;
  config: { feeds?: string[] };
  last_status: "idle" | "ok" | "error" | "blocked" | "skipped";
  last_error: string;
  last_run_at: string | null;
  /** Opt-in-Portalsuche verfügbar (StepStone, Indeed, LinkedIn) */
  portal_search?: boolean;
  /** Pause nach erkannter Sperre bis (UTC) */
  blocked_until?: string | null;
}

export interface SourceResult {
  source: string;
  status: string;
  found: number;
  new: number;
  filtered: number;
  error: string;
  duration_ms: number;
}

export interface RunSummary {
  run_id: number;
  status: string;
  found: number;
  new: number;
  duplicates: number;
  filtered: number;
  sources: SourceResult[];
  highlights: { id: number; title: string; company: string; score: number }[];
}

export interface SearchRun {
  id: number;
  profile_id: number | null;
  profile_name: string | null;
  trigger: "manual" | "schedule" | "import";
  status: "running" | "ok" | "partial" | "error" | "cancelled";
  found: number;
  new_count: number;
  duplicates: number;
  filtered: number;
  sources: SourceResult[];
  started_at: string;
  finished_at: string | null;
}

export interface DiscoveryProgress {
  run_id: number;
  phase: "start" | "source" | "source_done" | "done" | "error";
  source: string;
  message: string;
  step: number;
  total: number;
}

export interface BrowserStatus {
  node: string | null;
  playwright: boolean;
  running: boolean;
  channel: string;
  dir: string;
  package: string;
}

export interface JobPostingInput {
  source: string;
  external_id: string;
  url: string;
  title: string;
  company: string;
  location: string;
  remote_type: string;
  employment_type: string;
  salary_min: number | null;
  salary_max: number | null;
  salary_text: string;
  published_at: string | null;
  valid_through: string | null;
  description: string;
  tasks: string;
  requirements: string;
}

export interface FeedFilter {
  state?: "active" | "all" | JobState;
  min_score?: number | null;
  source?: string;
  profile_id?: number | null;
  q?: string;
  remote?: string;
  limit?: number;
}

// ----------------------------------------------------------------------------- KI & Matching (Phase 3)

export type AiJobStatus = "queued" | "running" | "done" | "error" | "cancelled";
export type AiAgentKey = "job_analyst" | "profile_matcher" | "text_editor" | "cv_import";

export interface AiJob {
  id: number;
  agent: string;
  status: AiJobStatus;
  priority: number;
  ref_type: string;
  ref_id: number | null;
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  output: any;
  error: string;
  cached: boolean;
  provider: string;
  model: string;
  attempts: number;
  tokens_in: number | null;
  tokens_out: number | null;
  duration_ms: number | null;
  cost_eur: number;
  created_at: string;
  started_at: string | null;
  finished_at: string | null;
  input?: unknown;
}

export interface AiMode {
  key: "eco" | "balanced" | "performance";
  label: string;
  description: string;
  num_ctx: number;
  num_thread: number | null;
  keep_alive: string;
  min_free_mb: number;
}

export interface AiAgentInfo {
  key: string;
  name: string;
  description: string;
  /** null = verfügbar, sonst geplante Phase */
  phase: number | null;
}

export interface AiStatusInfo {
  reachable: boolean;
  version: string | null;
  error: string | null;
  models: { name: string; size: number }[];
  configured_model: string;
  model: string | null;
  default_model: string;
  mode: AiMode["key"];
  modes: AiMode[];
  paused: boolean;
  current: number | null;
  waiting: string;
  free_memory_mb: number;
  queue: { queued: number; running: number; done: number; error: number; cancelled: number; tokens_in: number; tokens_out: number; cost_eur: number; cached: number };
  agents: AiAgentInfo[];
  budget: { limit_eur: number; spent_eur: number; note: string };
  providers: { key: string; name: string; enabled: boolean; cost: string; reason?: string }[];
}

export interface AiJobEvent {
  id: number;
  agent: string;
  status: AiJobStatus | "waiting";
  ref_type: string;
  ref_id: number | null;
  message: string;
}

export interface AiTokenEvent {
  id: number;
  chars: number;
  tail: string;
}

export type ReqStatus = "met" | "partial" | "missing";

export interface MatchRequirement {
  id: number;
  text: string;
  category: string;
  must: boolean;
  status: ReqStatus;
  evidence: string[];
}

export interface MatchReportData {
  score: number | null;
  categories: { key: string; label: string; weight: number; score: number | null; count: number }[];
  requirements: MatchRequirement[];
  keywords: [string, boolean][];
  missing_must: string[];
  suggestions: string[];
  notes: string[];
  method: string;
}

export interface ProfileMatcherOutput {
  assessments: { id: number; status: ReqStatus; evidence: string; reasoning?: string; evidence_verified?: boolean }[];
  overall: number;
  summary: string;
  _warnings?: string[];
}

export interface MatchResult {
  id: number;
  rule_score: number | null;
  ai_score: number | null;
  hybrid_score: number | null;
  report: MatchReportData;
  ai_job_id: number | null;
  created_at: string;
  ai: {
    job_id: number;
    status: AiJobStatus;
    error: string;
    model: string;
    tokens_in: number | null;
    tokens_out: number | null;
    duration_ms: number | null;
    output: ProfileMatcherOutput | null;
  } | null;
}

export interface MatchWeight {
  key: string;
  label: string;
  weight: number;
}

export interface CvImportData {
  headline?: string;
  summary?: string;
  experience: { company: string; title: string; location?: string; start_date?: string | null; end_date?: string | null; current?: boolean; description?: string }[];
  education: { institution: string; degree?: string; field?: string; location?: string; start_date?: string | null; end_date?: string | null; grade?: string; description?: string }[];
  skills: { name: string; category?: string }[];
  languages: { language: string; level?: string }[];
  certificates?: { name: string; issuer?: string }[];
  /** nur regelbasierter LaTeX-Import */
  projects?: { name: string; role?: string; context?: string; start_date?: string | null; end_date?: string | null }[];
  _warnings?: string[];
}

export interface ExcelImportRow {
  /** Blattindex × 100 000 + Zeile */
  id: number; sheet: string; sheet_index: number;
  row: number; position: string; company: string; location: string; applied_on: string | null;
  contact: string; source: string; salary_min: number | null; salary_max: number | null;
  status_text: string; color: "red" | "purple" | "green" | "none" | "other"; status: Status;
  steps: { status: Status; date: string | null }[]; warnings: string[]; exists: boolean;
}
export interface ExcelSheetInfo { index: number; name: string; hidden: boolean; rows: number; usable: boolean; reason: string | null; notes: string[] }
export interface ExcelImportPreview { file: string; sheets: ExcelSheetInfo[]; rows: ExcelImportRow[] }

// ----------------------------------------------------------------------------- Phase 4: Inbox & Kalender

export type MailCategory = "invitation" | "rejection" | "confirmation" | "request" | "offer" | "job_alert" | "other";

export interface EmailRow {
  id: number;
  source: "gmail" | "imap" | "import";
  from_addr: string;
  from_name: string;
  subject: string;
  snippet: string;
  received_at: string;
  category: MailCategory;
  category_source: "rule" | "manual";
  confidence: number | null;
  application_id: number | null;
  application: { position: string; company: string; status: Status } | null;
  is_read: boolean;
  archived: boolean;
  handled: boolean;
  attachment_count: number;
  suggested_status: Status | null;
}

export interface DateCandidate {
  starts_at: string;
  ends_at: string | null;
  all_day: boolean;
  snippet: string;
}

export interface EmailDraft {
  id: number;
  application_id: number | null;
  reply_to_email_id: number | null;
  to_addr: string;
  subject: string;
  body: string;
  status: "draft" | "approved" | "sent" | "failed";
  error: string;
  approved_at: string | null;
  sent_at: string | null;
  updated_at: string;
}

export interface EmailDetail extends EmailRow {
  body: string;
  to_addr: string;
  thread_id: string;
  attachments: { name: string; mime: string; size: number }[];
  reasons: string[];
  date_candidates: DateCandidate[];
  appointments: { id: number; title: string; starts_at: string }[];
  drafts: EmailDraft[];
}

export interface InboxFilter {
  category?: MailCategory | "";
  application_id?: number;
  archived?: boolean;
  unassigned?: boolean;
  open_suggestions?: boolean;
  query?: string;
  limit?: number;
}

export interface SyncRunRow {
  id: number;
  kind: "mail" | "calendar" | "import";
  trigger: "manual" | "auto" | "import";
  status: "running" | "ok" | "error";
  fetched: number;
  new_count: number;
  message: string;
  started_at: string;
  finished_at: string | null;
  account: string;
}

export interface MailAccount {
  id: number;
  email: string;
  status: "connected" | "error";
  last_error: string;
  last_sync_at: string | null;
  last_calendar_sync_at: string | null;
  created_at: string;
}

export interface GoogleStatus {
  client_configured: boolean;
  client_id_hint: string | null;
  keyring_available: boolean;
  connecting: boolean;
  mock: boolean;
  scopes: string[];
  accounts: MailAccount[];
}

export type DraftIntent = "accept" | "reschedule" | "decline" | "thanks" | "reply" | "followup";

export interface DraftTemplate {
  to: string;
  subject: string;
  body: string;
  language: "de" | "en";
  application_id: number | null;
}

export interface MailSyncResult {
  fetched: number;
  new: number;
  auto_status: number;
  run_id: number;
  /** Fehler einzelner Konten (andere Konten wurden trotzdem abgerufen) */
  errors: string[];
}

/** Feste Anbieter-Vorgabe für IMAP/SMTP (GMX, WEB.DE) */
export interface ImapPreset {
  key: string;
  name: string;
  imap: [string, number];
  smtp: [string, number];
  domains: string[];
  help: string;
}

export interface ImapAccount {
  id: number;
  email: string;
  preset: string;
  provider: string;
  status: "connected" | "error";
  last_error: string;
  last_sync_at: string | null;
  created_at: string;
}

export interface ImapStatus {
  accounts: ImapAccount[];
  presets: ImapPreset[];
  mock: boolean;
  keyring_available: boolean;
}

export interface CalSyncResult {
  pushed: number;
  pulled: number;
  removed_local: number;
  removed_remote: number;
}

export interface CalEvent {
  key: string;
  entry: "appointment" | "task" | "deadline";
  kind: string;
  title: string;
  start: string;
  end: string | null;
  all_day: boolean;
  location: string;
  application_id: number | null;
  ref_id: number;
  source: string;
  read_only: boolean;
  prep_minutes: number | null;
  reminder_minutes: number | null;
  done: boolean;
}

export interface CalConflict {
  id: number;
  title: string;
  kind: string;
  starts_at: string;
  ends_at: string | null;
  source: string;
  read_only: boolean;
  reason: string;
}

// ----------------------------------------------------------------------------- Workflow Center (Phase 5)

export type WfFieldKind = "text" | "textarea" | "number" | "select" | "multiselect" | "time" | "bool";
export interface WfField {
  key: string;
  label: string;
  kind: WfFieldKind;
  /** [Wert, Bezeichnung] */
  options: [string, string][];
  required: boolean;
  default: string;
  help: string;
  min: number | null;
  max: number | null;
}
export type WfCategory = "trigger" | "agent" | "condition" | "data" | "approval" | "integration" | "action";
export interface WfNodeType {
  key: string;
  category: WfCategory;
  name: string;
  description: string;
  /** null = ausführbar; Zahl = geplant für diese Phase */
  phase: number | null;
  fields: WfField[];
  /** "" = Standardausgang, sonst benannte Zweige */
  outputs: string[];
  needs: string;
  uses_ai: boolean;
}
export interface WfCatalog {
  nodes: WfNodeType[];
  condition_fields: [string, string][];
  variables_help: string;
  max_nodes: number;
  max_depth: number;
  max_runs_per_hour: number;
}
export interface WfNode {
  id: string;
  type: string;
  label?: string;
  x?: number;
  y?: number;
  config?: Record<string, string | number | boolean>;
  continue_on_error?: boolean;
}
export interface WfEdge {
  source: string;
  target: string;
  branch?: string;
}
export interface WfGraph {
  nodes: WfNode[];
  edges: WfEdge[];
}
export type WfRunStatus = "queued" | "running" | "waiting" | "ok" | "error" | "cancelled";
export type WfStepStatus = "running" | "waiting" | "ok" | "error" | "skipped" | "cancelled";
export interface WorkflowRow {
  id: number;
  name: string;
  description: string;
  builtin_key: string | null;
  enabled: boolean;
  graph: WfGraph;
  trigger_kind: string;
  last_run_at: string | null;
  created_at: string;
  updated_at: string;
  run_count: number;
  last_status: WfRunStatus | null;
  active_runs: number;
  warnings: string[];
}
export interface WfValidation {
  ok: boolean;
  errors: string[];
  warnings: string[];
  order?: string[];
}
export type WfRefType = "" | "application" | "job" | "email" | "appointment";
export interface WfRun {
  id: number;
  workflow_id: number;
  workflow: string;
  status: WfRunStatus;
  trigger: string;
  ref_type: WfRefType;
  ref_id: number | null;
  depth: number;
  current_node: string;
  error: string;
  created_at: string;
  started_at: string | null;
  finished_at: string | null;
  steps_done: number;
  steps_total: number;
  approval_pending: boolean;
}
export interface WfStep {
  node_id: string;
  node_type: string;
  status: WfStepStatus;
  output: Record<string, unknown> | null;
  message: string;
  ai_job_id: number | null;
  attempts: number;
  started_at: string;
  finished_at: string | null;
  model: string | null;
  duration_ms: number | null;
  cost_eur: number | null;
  ai_status: string | null;
}
export interface WfEffect {
  node_id: string;
  entity: "task" | "appointment" | "email_draft" | "document" | "application";
  entity_id: number;
  created_at: string;
}
export interface WfRunDetail extends WfRun {
  graph: WfGraph | null;
  payload: Record<string, unknown> | null;
  ref_label: string;
  steps: WfStep[];
  effects: WfEffect[];
}
export interface WfApproval {
  run_id: number;
  node_id: string;
  message: string;
  since: string;
  workflow: string;
  ref_type: WfRefType;
  ref_id: number | null;
  ref_label: string;
}
export interface WfStats {
  enabled: number;
  running: number;
  waiting: number;
  approvals: number;
  errors_24h: number;
}
export interface WfReport {
  text: string;
  counts: Record<string, number>;
  finished_at: string | null;
  workflow: string;
}

// ----------------------------------------------------------------------------- Interview Center (Phase 6)

export type IvCategory = "personal" | "motivation" | "technical" | "situational" | "reverse";
export type IvLanguage = "de" | "en";

export interface IvOverviewRow {
  id: number;
  position: string;
  status: Status;
  company_id: number;
  company: string;
  website: string;
  questions: number;
  answered: number;
  next_interview: string | null;
  research_at: string | null;
  last_score: number | null;
}

export interface IvSource {
  id: number;
  url: string;
  title: string;
  kind: "website" | "wikipedia" | "manual";
  fetched_at: string;
  status: "ok" | "error" | "blocked" | "skipped";
  error: string;
  chars: number;
}

export interface IvQuote {
  text: string;
  source: number;
}

export interface IvAiResearch {
  overview: string;
  points: { text: string; refs: string[] }[];
  _warnings?: string[];
}

export interface IvResearch {
  id: number;
  company_id: number;
  company: string;
  website: string;
  status: "ok" | "partial" | "error";
  sources: IvSource[];
  sections: Record<string, IvQuote[]>;
  labels: { key: string; label: string }[];
  log: string[];
  created_at: string;
  ai_job_id: number | null;
  ai: { job_id: number; status: AiJobStatus; output: IvAiResearch | null; error: string; model: string } | null;
}

export interface IvNote {
  id: number;
  url: string;
  title: string;
  chars: number;
  preview: string;
  created_at: string;
}

export interface IvQuestion {
  id: number;
  application_id: number;
  category: IvCategory;
  question: string;
  hint: string;
  situation: string;
  task: string;
  action: string;
  result: string;
  answer: string;
  experience_id: number | null;
  source: "rule" | "ai" | "manual";
  language: IvLanguage;
  sort_order: number;
  practiced: number;
  last_score: number | null;
  created_at: string;
  updated_at: string;
}

export interface IvPrep {
  application_id: number;
  saved: boolean;
  pitch: string;
  pitch_en: string;
  motivation: string;
  notes: string;
  updated_at: string;
  draft: { pitch: string; pitch_en: string; motivation: string };
  seconds: { pitch: number; pitch_en: number; draft_pitch: number; draft_pitch_en: number };
  research_quotes: number;
  experiences: number;
}

export interface IvAnalysis {
  method: string;
  score: number;
  words: number;
  seconds: number | null;
  wpm: number | null;
  star: { needed: boolean; situation: boolean; task: boolean; action: boolean; result: boolean };
  numbers: number;
  ich: number;
  wir: number;
  fillers: Record<string, number>;
  keywords_hit: string[];
  keywords_missing: string[];
  parts: { label: string; points: number; max: number }[];
  filler_penalty: number;
  strengths: string[];
  improvements: string[];
  followup: string | null;
}

export interface IvAnswer {
  id: number;
  position: number;
  kind: "main" | "followup";
  question_id: number | null;
  category: IvCategory;
  question: string;
  answer: string;
  input_mode: "text" | "voice";
  duration_s: number | null;
  analysis: IvAnalysis;
  ai: { job_id: number; status: AiJobStatus | null; output: { strengths: string[]; improvements: string[]; outline: string[]; _warnings?: string[] } | null; error: string | null } | null;
  created_at: string;
}

export interface IvSummary {
  method: string;
  score: number | null;
  answered: number;
  followups: number;
  planned: number;
  by_category: { category: IvCategory; score: number; count: number }[];
  top_improvements: { text: string; count: number }[];
  top_strengths: { text: string; count: number }[];
  voice_answers: number;
  speaking_seconds: number;
}

export interface IvSession {
  id: number;
  application_id: number | null;
  language: IvLanguage;
  status: "active" | "done" | "cancelled";
  plan: { question_id: number | null; category: IvCategory; question: string }[];
  position: number;
  followup: string;
  use_ai: boolean;
  summary: IvSummary | Record<string, never>;
  started_at: string;
  finished_at: string | null;
  job_title: string | null;
  company: string | null;
  current: { kind: "main" | "followup"; category: IvCategory; question: string; position: number } | null;
  total: number;
  answers: IvAnswer[];
  warning?: string;
}

export interface IvSessionRow {
  id: number;
  application_id: number | null;
  language: IvLanguage;
  status: IvSession["status"];
  score: number | null;
  started_at: string;
  finished_at: string | null;
  total: number;
  answered: number;
}

export interface IvSpeechStatus {
  available: boolean;
  binary: string | null;
  model: string | null;
  models: string[];
  reason: string;
  tools_dir: string;
  models_dir: string;
}

// ----------------------------------------------------------------------------- Phase 7: Analytics, Impact, Kosten, Demo

export type AnArea = "dashboard" | "applications" | "discovery" | "profile" | "documents" | "inbox" | "interview" | "calendar" | "workflows" | "analytics" | "settings" | "portfolio";
export interface AnPeriod { from: string; to: string; all: boolean; months?: number }
export interface AnGroup { label: string; total: number; submitted: number; interview: number; offer: number; interview_rate: number | null }
export interface AnStats { key: string; label: string; n: number; avg: number | null; median: number | null }
export interface AnCostRow {
  key: string; requests: number; done: number; errors: number; cached: number; tokens_in: number; tokens_out: number;
  duration_ms: number; avg_ms: number | null; cost_eur: number;
}
export interface AnCosts {
  by_month: AnCostRow[]; by_agent: AnCostRow[]; by_model: AnCostRow[]; total: AnCostRow | null;
  budget: { limit_eur: number; spent_month_eur: number; remaining_eur: number; note: string };
}
export interface AnAutomation {
  rate: number | null; automated: number; total: number;
  parts: { key: string; label: string; auto: number; total: number }[];
  workflow_runs: { ok: number; error: number; cancelled: number; open: number };
  status_changes: { manual: number; rule: number; workflow: number; import: number };
  emails_classified: number; ai_jobs: number; search: { runs: number; new_jobs: number };
}
export interface AnReport {
  period: AnPeriod; demo: boolean;
  applications: { total: number; submitted: number; rejected: number; invited: number; invite_rate: number | null; open: number; interviews: number; second_interviews: number; rejected_direct: number; rejected_after_invite: number };
  timeline: { month: string; sent: number; invited: number; rejected: number; open: number }[];
  funnel: { status: Status; label: string; count: number; rate: number | null }[];
  industries: AnGroup[]; positions: AnGroup[]; sources: AnGroup[];
  matching: { bands: (Omit<AnGroup, "offer">)[]; scored: number; unscored: number; avg: number | null };
  skill_gaps: { reports: number; items: { text: string; missing: number; partial: number; must: boolean }[] };
  process: AnStats[];
  automation: AnAutomation;
  costs: AnCosts;
}
export interface ImpactSettings { reference_min: Record<string, number>; hourly_rate: number; monthly_costs: number; tracking: boolean }
export interface ImpactActivity {
  key: string; label: string; unit: string; areas: AnArea[]; units: number; measured_min: number; per_unit_min: number | null;
  reference_per_unit_min: number | null; reference_min: number | null; saved_min: number | null; saved_pct: number | null;
}
export interface ImpactReport {
  period: AnPeriod; demo: boolean; settings: ImpactSettings; activities: ImpactActivity[]; other_min: number;
  totals: { compared: number; reference_min: number; measured_min: number; saved_min: number | null; saved_pct: number | null };
  automation_rate: number | null; value_eur: number | null;
  costs: { api_eur: number; other_eur: number; total_eur: number; submitted: number; per_application_eur: number | null };
}
export interface DashboardSummary {
  spent_month_eur: number; budget_eur: number; workflows_enabled: number; workflow_runs_month: number;
  saved_min_month: number | null; compared: number; automation_rate_month: number | null; demo: boolean;
}
export interface DemoStatus { enabled: boolean; seeded_at: string | null; demo_db_exists: boolean }
export interface CoverLetterOutput {
  subject: string; salutation: string; closing: string;
  paragraphs: { text: string; refs: string[] }[];
  _removed?: { text: string; reason: string }[];
  _warnings?: string[];
}

// Bewerbungsmappe: Anlagen (PDF) und Zusammenstellung zu einer PDF
export type AttachmentKind = "cover_letter" | "cv" | "certificate" | "reference" | "transcript" | "other";
export interface AttachmentRow {
  id: number; title: string; kind: AttachmentKind; application_id: number | null;
  file_name: string; pages: number; size: number; created_at: string;
}
export interface BundleItem { type: "document" | "attachment"; id: number }
export type BundlePartStatus = "ok" | "missing" | "not_compiled" | "stale" | "failed";
export interface BundlePart extends BundleItem { title: string; kind?: string; pages?: number; status: BundlePartStatus; compiled_at?: string | null }
export interface BundleRow {
  id: number; application_id: number | null; title: string; items: BundleItem[]; parts: BundlePart[];
  last_built_at: string | null; pages: number | null; size: number | null; updated_at: string;
}
export interface BundleBuild { pages: number; size: number; parts: { title: string; pages: number; start_page: number }[]; warnings: string[] }

// ----------------------------------------------------------------------------- An Anzeige anpassen
export type TailorChangeKind = "placeholder" | "date" | "reorder_bullets" | "reorder_skills" | "add_skill" | "old_company" | "old_position" | "subject" | "recipient" | "opening";
export interface TailorChange { id: string; kind: TailorChangeKind; label: string; before: string[]; after: string[]; default: boolean }
export interface TailorPlan {
  document_id: number;
  kind: string;
  mode: "visual" | "latex";
  has_job: boolean;
  changes: TailorChange[];
  coverage: { in_document: string[]; in_profile: string[]; missing: string[] };
  notes: string[];
}
export interface TailorApplied { applied: string[]; model: string; latex_source: string; version_id: number | null; updated_at: string }
export interface TailorPrepared {
  documents: { kind: string; document_id?: number; status: "no_master" | "kept" | "tailored"; applied?: number; message: string }[];
}

// ----------------------------------------------------------------------------- Prüfung (Regeln + Agent Quality Assurance) und Analytics-Bericht
export interface QaRuleIssue { document: string; document_id: number | null; severity: "error" | "warning" | "info"; message: string; quote: string | null }
export type QaCategory = "spelling" | "grammar" | "style" | "consistency" | "relevance" | "claim" | "format";
export interface QaOutput {
  issues: { severity: "error" | "warning" | "hint"; category: QaCategory; quote: string; message: string; suggestion?: string }[];
  summary: string;
  _warnings?: string[];
}
export interface AnalyticsAiOutput {
  summary: string;
  insights: { text: string; refs: string[] }[];
  next_steps: { text: string; refs: string[] }[];
  _warnings?: string[];
}

/** „Über CAREER OS“ (Einstellungen) */
export interface AppInfo {
  version: string;
  data_dir: string;
  log_file: string;
  /** neueste Einträge zuerst */
  log: string[];
  backups: { name: string; size: number; modified: string }[];
}
