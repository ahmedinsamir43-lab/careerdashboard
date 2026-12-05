import type {
  ApplicationDetail,
  ApplicationInput,
  ApplicationOverview,
  AssetInfo,
  CompileResult,
  DocumentRow,
  BackendError,
  EntityMap,
  EntityName,
  EnvironmentReport,
  OllamaStatus,
  Status,
  SystemStats,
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
  applicationArchive(id: number, archived: boolean): Promise<ApplicationDetail>;
  applicationDelete(id: number): Promise<void>;

  settingsGetAll(): Promise<Record<string, unknown>>;
  settingsSet(key: string, value: unknown): Promise<void>;

  systemStats(): Promise<SystemStats>;
  ollamaStatus(): Promise<OllamaStatus>;
  environmentCheck(): Promise<EnvironmentReport>;
  backupCreate(): Promise<string>;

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
    applicationArchive: (id, archived) => call("application_archive", { id, archived }),
    applicationDelete: (id) => call("application_delete", { id }),
    settingsGetAll: () => call("settings_get_all"),
    settingsSet: (key, value) => call("settings_set", { key, value }),
    systemStats: () => call("system_stats"),
    ollamaStatus: () => call("ollama_status"),
    environmentCheck: () => call("environment_check"),
    backupCreate: () => call("backup_create"),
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
  };
}

export const api: Backend = isTauri() ? createTauriBackend() : createPreviewBackend();
