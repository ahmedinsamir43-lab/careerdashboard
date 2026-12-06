import type {
  CvImportData, ExcelImportPreview,
  AppInfo, AttachmentKind,
  AttachmentRow,
  BundleBuild,
  TailorApplied,
  QaRuleIssue,
  TailorPlan,
  TailorPrepared,
  BundleItem,
  BundleRow,
  AiJob,
  AiJobEvent,
  AiStatusInfo,
  AiTokenEvent,
  MatchResult,
  MatchWeight,
  ApplicationDetail,
  ApplicationInput,
  ApplicationOverview,
  AssetInfo,
  BrowserStatus,
  FeedFilter,
  JobDetail,
  JobPostingInput,
  JobRow,
  JobSource,
  RunSummary,
  SearchRun,
  CompileResult,
  DocumentRow,
  BackendError,
  EntityMap,
  EntityName,
  EnvironmentReport,
  OllamaStatus,
  Status,
  SystemStats,
  CalConflict,
  CalEvent,
  CalSyncResult,
  DraftIntent,
  DraftTemplate,
  EmailDetail,
  EmailDraft,
  EmailRow,
  GoogleStatus,
  InboxFilter,
  MailSyncResult,
  ImapStatus,
  WfApproval,
  WfCatalog,
  WfGraph,
  WfRefType,
  WfReport,
  WfRun,
  WfRunDetail,
  WfStats,
  WfValidation,
  WorkflowRow,
  SyncRunRow,
  IvLanguage,
  IvNote,
  IvOverviewRow,
  IvPrep,
  IvQuestion,
  IvResearch,
  IvSession,
  IvSessionRow,
  IvSpeechStatus,
  AnArea,
  AnCosts,
  AnReport,
  DashboardSummary,
  DemoStatus,
  ImpactReport,
  ImpactSettings,
} from "../types";
import { createPreviewBackend } from "./preview";

export type Filter = Record<string, string | number | boolean | null>;
export type Data = Record<string, unknown>;

/**
 * Schnittstelle zum Backend. In der Desktop-App wird sie über Tauri-Commands (Rust/SQLite)
 * erfüllt. Im reinen Browser (`npm run dev` ohne Tauri) steht eine Vorschau-Implementierung
 * mit localStorage zur Verfügung – ausschließlich für Entwicklung und UI-Tests.
 */
export interface Backend {
  readonly kind: "tauri" | "preview";
  list<E extends EntityName>(entity: E, filter?: Filter): Promise<EntityMap[E][]>;
  get<E extends EntityName>(entity: E, id: number): Promise<EntityMap[E]>;
  create<E extends EntityName>(entity: E, data: Data): Promise<EntityMap[E]>;
  update<E extends EntityName>(entity: E, id: number, data: Data): Promise<EntityMap[E]>;
  remove(entity: EntityName, id: number): Promise<void>;
  reorder(entity: EntityName, ids: number[]): Promise<void>;

  applicationOverview(includeArchived: boolean): Promise<ApplicationOverview[]>;
  applicationGet(id: number): Promise<ApplicationDetail>;
  applicationCreate(data: ApplicationInput): Promise<ApplicationDetail>;
  applicationUpdate(id: number, data: ApplicationInput): Promise<ApplicationDetail>;
  applicationMove(id: number, status: Status, orderedIds: number[], note?: string): Promise<ApplicationDetail>;
  /** Schnellbearbeitung: Rückgabe = Historien-IDs für „Rückgängig“ */
  /** on = Datum des Ereignisses (YYYY-MM-DD), sonst jetzt */
  applicationsMoveMany(ids: number[], status: Status, note?: string, on?: string): Promise<number[]>;
  statusHistorySetDate(id: number, date: string): Promise<void>;
  /** Gespräch vor der Absage nachtragen (bzw. Gespräch → Absage); Rückgabe: Historien-IDs */
  applicationsRejectAfterInterview(ids: number[], stage: "interview" | "second_interview", on?: string): Promise<number[]>;
  applicationsUndoMoves(historyIds: number[]): Promise<number>;
  /** Excel-Übersicht wählen (reuse = zuletzt gewählte Datei); null = abgebrochen */
  excelImportPreview(reuse: boolean): Promise<ExcelImportPreview | null>;
  excelImportApply(rows: number[]): Promise<{ created: number; skipped: number }>;
  applicationArchive(id: number, archived: boolean): Promise<ApplicationDetail>;
  applicationDelete(id: number): Promise<void>;

  settingsGetAll(): Promise<Record<string, unknown>>;
  settingsSet(key: string, value: unknown): Promise<void>;

  systemStats(): Promise<SystemStats>;
  ollamaStatus(): Promise<OllamaStatus>;
  environmentCheck(): Promise<EnvironmentReport>;
  backupCreate(): Promise<string>;
  appInfo(): Promise<AppInfo>;

  // Document Studio
  documentAssets(documentId: number): Promise<AssetInfo[]>;
  documentAssetPut(documentId: number, name: string, data: Uint8Array): Promise<AssetInfo>;
  documentAssetGet(id: number): Promise<ArrayBuffer>;
  documentAssetDelete(id: number): Promise<void>;
  latexEngines(): Promise<string[]>;
  latexCompile(documentId: number, source: string, engine: string, timeoutSecs?: number): Promise<CompileResult>;
  latexCancel(): Promise<boolean>;
  latexPdf(documentId: number): Promise<ArrayBuffer>;
  /** Native Speichern-Dialoge (Pfad wird nur in Rust gewählt); null = abgebrochen */
  documentExportPdf(documentId: number, fileName: string): Promise<string | null>;
  documentExportLatex(documentId: number, fileName: string, source: string): Promise<string | null>;
  documentOpenTex(): Promise<{ name: string; content: string } | null>;
  documentImportZip(kind: string): Promise<DocumentRow | null>;

  // Job Discovery
  discoverySources(): Promise<JobSource[]>;
  discoverySourceSet(key: string, enabled: boolean, config?: { feeds: string[] }): Promise<void>;
  discoveryPortalConsent(enabled: boolean, accepted: boolean): Promise<{ enabled: boolean; consent_at: string | null }>;
  discoveryRun(profileId: number): Promise<void>;
  discoveryCancel(): Promise<void>;
  discoveryStatus(): Promise<{ running: boolean; new_jobs: number }>;
  discoveryRuns(limit?: number): Promise<SearchRun[]>;
  discoveryFeed(filter: FeedFilter): Promise<JobRow[]>;
  discoveryJob(id: number): Promise<JobDetail>;
  discoveryRescore(): Promise<number>;
  /** kind: email | mcp | feed | url | postings */
  discoveryImport(kind: string, payload: string | JobPostingInput[], profileId?: number | null): Promise<RunSummary>;
  discoveryTakeOver(id: number, company?: string): Promise<{ application_id: number; existing: boolean }>;
  browserStatus(): Promise<BrowserStatus>;
  browserSetup(): Promise<string>;
  browserOpen(source: string, query: string, location: string, radius: number): Promise<string>;
  browserCapture(): Promise<{ url: string; structured: boolean; postings: JobPostingInput[] }>;
  browserClose(): Promise<void>;
  openExternal(url: string): Promise<void>;
  /** Ereignisse des Suchmonitors (nur Desktop); gibt eine Abmeldefunktion zurück */
  onDiscovery(progress: (p: import("../types").DiscoveryProgress) => void, finished: (s: RunSummary) => void): Promise<() => void>;

  // KI (lokal, optional) & Matching
  aiStatus(): Promise<AiStatusInfo>;
  aiConfigure(opts: { mode?: string; model?: string }): Promise<void>;
  aiPause(paused: boolean): Promise<void>;
  aiEnqueue(agent: string, input: unknown, opts?: { priority?: number; refType?: string; refId?: number | null; fresh?: boolean }): Promise<AiJob>;
  aiJobs(opts?: { refType?: string; refId?: number; limit?: number }): Promise<AiJob[]>;
  aiJob(id: number): Promise<AiJob>;
  aiCancel(id: number): Promise<void>;
  aiRetry(id: number): Promise<void>;
  aiClear(): Promise<number>;
  onAi(job: (e: AiJobEvent) => void, token: (e: AiTokenEvent) => void): Promise<() => void>;
  matchWeights(): Promise<MatchWeight[]>;
  /** null = Standardgewichte wiederherstellen */
  matchWeightsSet(weights: Record<string, number> | null): Promise<void>;
  matchAnalyze(subjectType: "application" | "job", id: number): Promise<MatchResult>;
  matchLatest(subjectType: "application" | "job", id: number): Promise<MatchResult | null>;
  matchAi(subjectType: "application" | "job", id: number): Promise<MatchResult>;
  cvDocxText(data: Uint8Array): Promise<string>;
  cvImportApply(data: unknown): Promise<Record<string, number>>;
  cvParseLatex(source: string): Promise<CvImportData>;

  // Google (optional), Posteingang, Entwürfe, Kalender
  googleStatus(): Promise<GoogleStatus>;
  googleSetClient(clientId: string, clientSecret: string): Promise<void>;
  googleClearClient(): Promise<void>;
  googleConnect(): Promise<{ id: number; email: string }>;
  googleCancelConnect(): Promise<void>;
  googleDisconnect(accountId: number): Promise<void>;
  imapStatus(): Promise<ImapStatus>;
  imapConnect(email: string, password: string): Promise<{ id: number; email: string; provider: string; messages: number }>;
  imapDisconnect(accountId: number): Promise<void>;

  // Workflow Center (Phase 5)
  workflowCatalog(): Promise<WfCatalog>;
  workflowList(): Promise<WorkflowRow[]>;
  workflowGet(id: number): Promise<WorkflowRow>;
  workflowValidate(graph: WfGraph): Promise<WfValidation>;
  workflowSave(id: number | null, name: string, description: string, graph: WfGraph): Promise<WorkflowRow>;
  workflowSetEnabled(id: number, enabled: boolean): Promise<WorkflowRow>;
  workflowDelete(id: number): Promise<void>;
  workflowDuplicate(id: number): Promise<WorkflowRow>;
  workflowReset(id: number): Promise<WorkflowRow>;
  workflowRun(id: number, refType?: WfRefType, refId?: number | null): Promise<number>;
  workflowRuns(workflowId?: number | null, limit?: number): Promise<WfRun[]>;
  workflowRunDetail(id: number): Promise<WfRunDetail>;
  workflowCancel(id: number): Promise<void>;
  workflowDecide(runId: number, nodeId: string, approved: boolean, note?: string): Promise<void>;
  workflowApprovals(): Promise<WfApproval[]>;
  workflowStats(): Promise<WfStats>;
  workflowReportLatest(): Promise<WfReport | null>;
  onWorkflow(changed: () => void): Promise<() => void>;
  interviewOverview(): Promise<IvOverviewRow[]>;
  researchRun(companyId: number, useWikipedia: boolean): Promise<IvResearch>;
  researchLatest(companyId: number): Promise<IvResearch | null>;
  researchNotes(companyId: number): Promise<IvNote[]>;
  researchNoteAdd(companyId: number, note: { url: string; title: string; text: string }): Promise<number>;
  researchNoteDelete(id: number): Promise<void>;
  researchAi(researchId: number): Promise<IvResearch>;
  interviewQuestions(applicationId: number): Promise<IvQuestion[]>;
  interviewQuestionsGenerate(applicationId: number, language: IvLanguage): Promise<{ added: number; removed: number; total: number }>;
  interviewPrepGet(applicationId: number): Promise<IvPrep>;
  interviewPrepSave(applicationId: number, data: { pitch: string; pitch_en: string; motivation: string; notes: string }): Promise<IvPrep>;
  sessionStart(o: { applicationId: number | null; language: IvLanguage; count: number; categories: string[]; useAi: boolean }): Promise<IvSession>;
  sessionAnswer(sessionId: number, answer: string, o?: { inputMode?: "text" | "voice"; durationS?: number | null; skip?: boolean }): Promise<IvSession>;
  sessionFinish(sessionId: number, cancel?: boolean): Promise<IvSession>;
  sessionGet(sessionId: number): Promise<IvSession>;
  sessions(applicationId?: number | null): Promise<IvSessionRow[]>;
  sessionDelete(sessionId: number): Promise<void>;
  speechStatus(): Promise<IvSpeechStatus>;
  transcribe(wavBase64: string, language: IvLanguage): Promise<{ text: string; seconds: number }>;
  analyticsReport(from?: string | null, to?: string | null): Promise<AnReport>;
  analyticsImpact(from?: string | null, to?: string | null): Promise<ImpactReport>;
  analyticsCosts(from?: string | null, to?: string | null): Promise<AnCosts>;
  analyticsDashboard(): Promise<DashboardSummary>;
  activityTrack(area: AnArea, seconds: number): Promise<boolean>;
  activityClear(): Promise<number>;
  impactSettingsSet(settings: ImpactSettings): Promise<void>;
  demoStatus(): Promise<DemoStatus>;
  demoSet(enabled: boolean, reset?: boolean): Promise<DemoStatus>;
  coverLetterEnqueue(applicationId: number, language: IvLanguage, fresh?: boolean): Promise<AiJob>;
  coverLetterLatest(applicationId: number): Promise<AiJob | null>;
  /** Regelprüfung eines Dokuments (ohne KI) */
  documentCheck(documentId: number): Promise<QaRuleIssue[]>;
  qaEnqueue(documentId: number, fresh?: boolean): Promise<AiJob>;
  qaLatest(documentId: number): Promise<AiJob | null>;
  analyticsAiEnqueue(from: string | null, to: string | null, fresh?: boolean): Promise<AiJob>;
  analyticsAiLatest(): Promise<AiJob | null>;

  // Bewerbungsmappe
  attachmentList(): Promise<AttachmentRow[]>;
  attachmentAdd(fileName: string, data: Uint8Array, kind: AttachmentKind, applicationId: number | null): Promise<AttachmentRow>;
  attachmentUpdate(id: number, title: string, kind: AttachmentKind, applicationId: number | null): Promise<AttachmentRow>;
  attachmentDelete(id: number): Promise<void>;
  attachmentPdf(id: number): Promise<ArrayBuffer>;
  bundleList(applicationId?: number | null): Promise<BundleRow[]>;
  bundleSuggest(applicationId: number): Promise<BundleItem[]>;
  bundleSave(b: { id?: number | null; applicationId: number | null; title: string; items: BundleItem[] }): Promise<number>;
  bundleDelete(id: number): Promise<void>;
  bundleBuild(id: number): Promise<BundleBuild>;
  bundlePdf(id: number): Promise<ArrayBuffer>;
  /** Nativer Speichern-Dialog; null = abgebrochen */
  bundleExport(id: number, fileName: string): Promise<string | null>;
  // An Anzeige anpassen (Muster → Kopie je Bewerbung)
  tailorPreview(documentId: number): Promise<TailorPlan>;
  tailorApply(documentId: number, changeIds: string[]): Promise<TailorApplied>;
  tailorPrepare(applicationId: number): Promise<TailorPrepared>;
  mailSync(trigger?: "manual" | "auto"): Promise<MailSyncResult>;
  mailImportText(raw: string): Promise<{ stored: { id: number; category: string; application_id: number | null; auto_status: string | null } | null }>;
  mailImportFiles(): Promise<{ files: number; new: number; duplicates: number; errors: string[] }>;
  inboxList(filter?: InboxFilter): Promise<EmailRow[]>;
  inboxCounts(): Promise<{ unread: number; suggestions: number }>;
  inboxGet(id: number): Promise<EmailDetail>;
  inboxUpdate(id: number, patch: Partial<Pick<EmailRow, "category" | "application_id" | "is_read" | "archived" | "handled">>): Promise<EmailDetail>;
  inboxApplyStatus(id: number): Promise<ApplicationDetail>;
  inboxCreateAppointment(emailId: number, data: Record<string, unknown>): Promise<{ id: number; conflicts: CalConflict[] }>;
  onInbox(changed: () => void): Promise<() => void>;
  draftTemplate(opts: { emailId?: number | null; applicationId?: number | null; intent: DraftIntent }): Promise<DraftTemplate>;
  draftsList(opts?: { emailId?: number; applicationId?: number }): Promise<EmailDraft[]>;
  draftCreate(d: { emailId?: number | null; applicationId?: number | null; to: string; subject: string; body: string }): Promise<EmailDraft>;
  draftUpdate(id: number, d: { to: string; subject: string; body: string }): Promise<EmailDraft>;
  draftApprove(id: number, approved: boolean): Promise<EmailDraft>;
  draftSend(id: number): Promise<EmailDraft>;
  draftDelete(id: number): Promise<void>;
  draftMailto(id: number): Promise<void>;
  syncRuns(limit?: number): Promise<SyncRunRow[]>;
  calendarEvents(from: string, to: string): Promise<CalEvent[]>;
  calendarConflicts(startsAt: string, endsAt?: string | null, prepMinutes?: number | null, excludeId?: number | null): Promise<CalConflict[]>;
  calendarExportIcs(ids?: number[] | null): Promise<number | null>;
  calendarImportIcs(): Promise<{ new: number; updated: number } | null>;
  calendarImportIcsText(text: string): Promise<{ new: number; updated: number }>;
  googleCalendarSync(trigger?: "manual" | "auto"): Promise<CalSyncResult>;
}

function toBase64(data: Uint8Array): string {
  let s = "";
  for (let i = 0; i < data.length; i += 0x8000) s += String.fromCharCode(...data.subarray(i, i + 0x8000));
  return btoa(s);
}

export function isTauri(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function errorMessage(e: unknown): string {
  if (e && typeof e === "object" && "message" in e) return String((e as BackendError).message);
  return String(e);
}

function createTauriBackend(): Backend {
  // Dynamischer Import, damit der Browser-Build ohne Tauri-Laufzeit funktioniert.
  const call = async <T>(cmd: string, args?: Record<string, unknown>): Promise<T> => {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>(cmd, args);
  };
  return {
    kind: "tauri",
    list: (entity, filter) => call("entity_list", { entity, filter: filter ?? null }),
    get: (entity, id) => call("entity_get", { entity, id }),
    create: (entity, data) => call("entity_create", { entity, data }),
    update: (entity, id, data) => call("entity_update", { entity, id, data }),
    remove: (entity, id) => call("entity_delete", { entity, id }),
    reorder: (entity, ids) => call("entity_reorder", { entity, ids }),
    applicationOverview: (includeArchived) => call("application_overview", { includeArchived }),
    applicationGet: (id) => call("application_get", { id }),
    applicationCreate: (data) => call("application_create", { data }),
    applicationUpdate: (id, data) => call("entity_update", { entity: "application", id, data }),
    applicationMove: (id, status, orderedIds, note) =>
      call("application_move", { id, status, orderedIds, note: note ?? null }),
    applicationsMoveMany: (ids, status, note, on) => call("applications_move_many", { ids, status, note: note ?? null, on: on ?? null }),
    statusHistorySetDate: (id, date) => call("status_history_set_date", { id, date }),
    applicationsRejectAfterInterview: (ids, stage, on) => call("applications_reject_after_interview", { ids, stage, on: on ?? null }),
    applicationsUndoMoves: (historyIds) => call("applications_undo_moves", { historyIds }),
    excelImportPreview: (reuse) => call("excel_import_preview", { reuse }),
    excelImportApply: (rows) => call("excel_import_apply", { rows }),
    applicationArchive: (id, archived) => call("application_archive", { id, archived }),
    applicationDelete: (id) => call("application_delete", { id }),
    settingsGetAll: () => call("settings_get_all"),
    settingsSet: (key, value) => call("settings_set", { key, value }),
    systemStats: () => call("system_stats"),
    ollamaStatus: () => call("ollama_status"),
    environmentCheck: () => call("environment_check"),
    backupCreate: () => call("backup_create"),
    appInfo: () => call("app_info"),
    documentAssets: (documentId) => call("document_assets", { documentId }),
    documentAssetPut: (documentId, name, data) => call("document_asset_put", { documentId, name, dataBase64: toBase64(data) }),
    documentAssetGet: (id) => call("document_asset_get", { id }),
    documentAssetDelete: (id) => call("document_asset_delete", { id }),
    latexEngines: () => call("latex_engines"),
    latexCompile: (documentId, source, engine, timeoutSecs) =>
      call("latex_compile", { documentId, source, engine, timeoutSecs: timeoutSecs ?? null }),
    latexCancel: () => call("latex_cancel"),
    latexPdf: (documentId) => call("latex_pdf", { documentId }),
    documentExportPdf: (documentId, fileName) => call("document_export_pdf", { documentId, fileName }),
    documentExportLatex: (documentId, fileName, source) => call("document_export_latex", { documentId, fileName, source }),
    documentOpenTex: () => call("document_open_tex"),
    documentImportZip: (kind) => call("document_import_zip", { kind }),
    discoverySources: () => call("discovery_sources"),
    discoverySourceSet: (key, enabled, config) => call("discovery_source_set", { key, enabled, config: config ?? null }),
    discoveryPortalConsent: (enabled, accepted) => call("discovery_portal_consent", { enabled, accepted }),
    discoveryRun: (profileId) => call("discovery_run", { profileId }),
    discoveryCancel: () => call("discovery_cancel"),
    discoveryStatus: () => call("discovery_status"),
    discoveryRuns: (limit) => call("discovery_runs", { limit: limit ?? null }),
    discoveryFeed: (filter) => call("discovery_feed", { filter }),
    discoveryJob: (id) => call("discovery_job", { id }),
    discoveryRescore: () => call("discovery_rescore"),
    discoveryImport: (kind, payload, profileId) => call("discovery_import", { kind, payload, profileId: profileId ?? null }),
    discoveryTakeOver: (id, company) => call("discovery_take_over", { id, company: company ?? null }),
    browserStatus: () => call("discovery_browser_status"),
    browserSetup: () => call("discovery_browser_setup"),
    browserOpen: (source, query, location, radius) => call("discovery_browser_open", { source, query, location, radius }),
    browserCapture: () => call("discovery_browser_capture"),
    browserClose: () => call("discovery_browser_close"),
    openExternal: (url) => call("open_external", { url }),
    aiStatus: () => call("ai_status"),
    aiConfigure: (opts) => call("ai_configure", { mode: opts.mode ?? null, model: opts.model ?? null }),
    aiPause: (paused) => call("ai_pause", { paused }),
    aiEnqueue: (agent, input, o) =>
      call("ai_enqueue", { agent, input, priority: o?.priority ?? null, refType: o?.refType ?? null, refId: o?.refId ?? null, fresh: o?.fresh ?? null }),
    aiJobs: (o) => call("ai_jobs", { refType: o?.refType ?? null, refId: o?.refId ?? null, limit: o?.limit ?? null }),
    aiJob: (id) => call("ai_job", { id }),
    aiCancel: (id) => call("ai_cancel", { id }),
    aiRetry: (id) => call("ai_retry", { id }),
    aiClear: () => call("ai_clear"),
    onAi: async (job, token) => {
      const { listen } = await import("@tauri-apps/api/event");
      const u1 = await listen<AiJobEvent>("ai-job", (e) => job(e.payload));
      const u2 = await listen<AiTokenEvent>("ai-token", (e) => token(e.payload));
      return () => {
        u1();
        u2();
      };
    },
    matchWeights: () => call("match_weights"),
    matchWeightsSet: (weights) => call("match_weights_set", { weights }),
    matchAnalyze: (subjectType, id) => call("match_analyze", { subjectType, id }),
    matchLatest: (subjectType, id) => call("match_latest", { subjectType, id }),
    matchAi: (subjectType, id) => call("match_ai", { subjectType, id }),
    cvDocxText: (data) => call("cv_docx_text", { data: toBase64(data) }),
    cvImportApply: (data) => call("cv_import_apply", { data }),
    cvParseLatex: (source) => call("cv_parse_latex", { source }),
    googleStatus: () => call("google_status"),
    googleSetClient: (clientId, clientSecret) => call("google_set_client", { clientId, clientSecret }),
    googleClearClient: () => call("google_clear_client"),
    googleConnect: () => call("google_connect"),
    googleCancelConnect: () => call("google_cancel_connect"),
    googleDisconnect: (accountId) => call("google_disconnect", { accountId }),
    imapStatus: () => call("imap_status"),
    imapConnect: (email, password) => call("imap_connect", { email, password }),
    imapDisconnect: (accountId) => call("imap_disconnect", { accountId }),
    workflowCatalog: () => call("workflow_catalog"),
    workflowList: () => call("workflow_list"),
    workflowGet: (id) => call("workflow_get", { id }),
    workflowValidate: (graph) => call("workflow_validate", { graph }),
    workflowSave: (id, name, description, graph) => call("workflow_save", { id, name, description, graph }),
    workflowSetEnabled: (id, enabled) => call("workflow_set_enabled", { id, enabled }),
    workflowDelete: (id) => call("workflow_delete", { id }),
    workflowDuplicate: (id) => call("workflow_duplicate", { id }),
    workflowReset: (id) => call("workflow_reset", { id }),
    workflowRun: (id, refType, refId) => call("workflow_run", { id, refType: refType || null, refId: refType ? (refId ?? null) : null }),
    workflowRuns: (workflowId, limit) => call("workflow_runs", { workflowId: workflowId ?? null, limit: limit ?? null }),
    workflowRunDetail: (id) => call("workflow_run_detail", { id }),
    workflowCancel: (id) => call("workflow_cancel", { id }),
    workflowDecide: (runId, nodeId, approved, note) => call("workflow_decide", { runId, nodeId, approved, note: note ?? null }),
    workflowApprovals: () => call("workflow_approvals"),
    workflowStats: () => call("workflow_stats"),
    workflowReportLatest: () => call("workflow_report_latest"),
    onWorkflow: async (changed) => {
      const { listen } = await import("@tauri-apps/api/event");
      return listen("workflow-changed", () => changed());
    },
    interviewOverview: () => call("interview_overview"),
    researchRun: (companyId, useWikipedia) => call("interview_research_run", { companyId, useWikipedia }),
    researchLatest: (companyId) => call("interview_research_latest", { companyId }),
    researchNotes: (companyId) => call("interview_research_notes", { companyId }),
    researchNoteAdd: (companyId, n) => call("interview_research_note_add", { companyId, url: n.url, title: n.title, text: n.text }),
    researchNoteDelete: (id) => call("interview_research_note_delete", { id }),
    researchAi: (researchId) => call("interview_research_ai", { researchId }),
    interviewQuestions: (applicationId) => call("interview_questions", { applicationId }),
    interviewQuestionsGenerate: (applicationId, language) => call("interview_questions_generate", { applicationId, language }),
    interviewPrepGet: (applicationId) => call("interview_prep_get", { applicationId }),
    interviewPrepSave: (applicationId, data) => call("interview_prep_save", { applicationId, data }),
    sessionStart: (o) => call("interview_session_start", { applicationId: o.applicationId, language: o.language, count: o.count, categories: o.categories, useAi: o.useAi }),
    sessionAnswer: (sessionId, answer, o) =>
      call("interview_session_answer", { sessionId, answer, inputMode: o?.inputMode ?? "text", durationS: o?.durationS ?? null, skip: o?.skip ?? false }),
    sessionFinish: (sessionId, cancel) => call("interview_session_finish", { sessionId, cancel: cancel ?? false }),
    sessionGet: (sessionId) => call("interview_session_get", { sessionId }),
    sessions: (applicationId) => call("interview_sessions", { applicationId: applicationId ?? null }),
    sessionDelete: (sessionId) => call("interview_session_delete", { sessionId }),
    speechStatus: () => call("interview_speech_status"),
    transcribe: (wavBase64, language) => call("interview_transcribe", { wavBase64, language }),
    analyticsReport: (from, to) => call("analytics_report", { from: from || null, to: to || null }),
    analyticsImpact: (from, to) => call("analytics_impact", { from: from || null, to: to || null }),
    analyticsCosts: (from, to) => call("analytics_costs", { from: from || null, to: to || null }),
    analyticsDashboard: () => call("analytics_dashboard"),
    activityTrack: (area, seconds) => call("activity_track", { area, seconds }),
    activityClear: () => call("activity_clear"),
    impactSettingsSet: (settings) => call("impact_settings_set", { settings }),
    demoStatus: () => call("demo_status"),
    demoSet: (enabled, reset) => call("demo_set", { enabled, reset: reset ?? false }),
    coverLetterEnqueue: (applicationId, language, fresh) => call("cover_letter_enqueue", { applicationId, language, fresh: fresh ?? false }),
    coverLetterLatest: (applicationId) => call("cover_letter_latest", { applicationId }),
    documentCheck: (documentId) => call("document_check", { documentId }),
    qaEnqueue: (documentId, fresh) => call("qa_enqueue", { documentId, fresh: fresh ?? false }),
    qaLatest: (documentId) => call("qa_latest", { documentId }),
    analyticsAiEnqueue: (from, to, fresh) => call("analytics_ai_enqueue", { from, to, fresh: fresh ?? false }),
    analyticsAiLatest: () => call("analytics_ai_latest", {}),
    attachmentList: () => call("attachment_list"),
    attachmentAdd: (fileName, data, kind, applicationId) => call("attachment_add", { fileName, dataBase64: toBase64(data), kind, applicationId }),
    attachmentUpdate: (id, title, kind, applicationId) => call("attachment_update", { id, title, kind, applicationId }),
    attachmentDelete: (id) => call("attachment_delete", { id }),
    attachmentPdf: (id) => call("attachment_pdf", { id }),
    bundleList: (applicationId) => call("bundle_list", { applicationId: applicationId ?? null }),
    bundleSuggest: (applicationId) => call("bundle_suggest", { applicationId }),
    bundleSave: (b) => call("bundle_save", { id: b.id ?? null, applicationId: b.applicationId, title: b.title, items: b.items }),
    bundleDelete: (id) => call("bundle_delete", { id }),
    bundleBuild: (id) => call("bundle_build", { id }),
    bundlePdf: (id) => call("bundle_pdf", { id }),
    bundleExport: (id, fileName) => call("bundle_export", { id, fileName }),
    tailorPreview: (documentId) => call("tailor_preview", { documentId }),
    tailorApply: (documentId, changeIds) => call("tailor_apply", { documentId, changeIds }),
    tailorPrepare: (applicationId) => call("tailor_prepare", { applicationId }),
    mailSync: (trigger) => call("mail_sync", { trigger: trigger ?? null }),
    mailImportText: (raw) => call("mail_import_text", { raw }),
    mailImportFiles: () => call("mail_import_files"),
    inboxList: (filter) => call("inbox_list", { filter: filter ?? null }),
    inboxCounts: () => call("inbox_counts"),
    inboxGet: (id) => call("inbox_get", { id }),
    inboxUpdate: (id, patch) => call("inbox_update", { id, patch }),
    inboxApplyStatus: (id) => call("inbox_apply_status", { id }),
    inboxCreateAppointment: (emailId, data) => call("inbox_create_appointment", { emailId, data }),
    onInbox: async (changed) => {
      const { listen } = await import("@tauri-apps/api/event");
      return listen("inbox-changed", () => changed());
    },
    draftTemplate: (o) => call("draft_template", { emailId: o.emailId ?? null, applicationId: o.applicationId ?? null, intent: o.intent }),
    draftsList: (o) => call("drafts_list", { emailId: o?.emailId ?? null, applicationId: o?.applicationId ?? null }),
    draftCreate: (d) => call("draft_create", { emailId: d.emailId ?? null, applicationId: d.applicationId ?? null, to: d.to, subject: d.subject, body: d.body }),
    draftUpdate: (id, d) => call("draft_update", { id, ...d }),
    draftApprove: (id, approved) => call("draft_approve", { id, approved }),
    draftSend: (id) => call("draft_send", { id }),
    draftDelete: (id) => call("draft_delete", { id }),
    draftMailto: (id) => call("draft_mailto", { id }),
    syncRuns: (limit) => call("sync_runs", { limit: limit ?? null }),
    calendarEvents: (from, to) => call("calendar_events", { from, to }),
    calendarConflicts: (startsAt, endsAt, prepMinutes, excludeId) =>
      call("calendar_conflicts", { startsAt, endsAt: endsAt ?? null, prepMinutes: prepMinutes ?? null, excludeId: excludeId ?? null }),
    calendarExportIcs: (ids) => call("calendar_export_ics", { ids: ids ?? null }),
    calendarImportIcs: () => call("calendar_import_ics"),
    calendarImportIcsText: (text) => call("calendar_import_ics_text", { text }),
    googleCalendarSync: (trigger) => call("google_calendar_sync", { trigger: trigger ?? null }),
    onDiscovery: async (progress, finished) => {
      const { listen } = await import("@tauri-apps/api/event");
      const u1 = await listen<import("../types").DiscoveryProgress>("discovery-progress", (e) => progress(e.payload));
      const u2 = await listen<RunSummary>("discovery-finished", (e) => finished(e.payload));
      return () => {
        u1();
        u2();
      };
    },
  };
}

export const api: Backend = isTauri() ? createTauriBackend() : createPreviewBackend();
