import type {
  ApplicationDetail,
  ApplicationInput,
  ApplicationOverview,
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
  };
}

export const api: Backend = isTauri() ? createTauriBackend() : createPreviewBackend();
