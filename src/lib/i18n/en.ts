/**
 * Englische Oberflächentexte (O3), nach Bereichen getrennt. Schlüssel = deutscher Originaltext;
 * Vollständigkeit und Widerspruchsfreiheit prüft `i18n.test.ts`.
 */
import { CORE } from "./en/core";
import { COMMS } from "./en/comms";
import { DOCUMENTS } from "./en/documents";
import { INTELLIGENCE } from "./en/intelligence";
import { PIPELINE } from "./en/pipeline";
import { WORKSPACE } from "./en/workspace";

export const EN_PARTS: Record<string, Record<string, string>> = { CORE, WORKSPACE, DOCUMENTS, PIPELINE, COMMS, INTELLIGENCE };

export const EN: Record<string, string> = Object.assign({}, ...Object.values(EN_PARTS));
