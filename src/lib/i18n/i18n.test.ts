import { describe, expect, it } from "vitest";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { EN, EN_PARTS } from "./en";
import { getLang, setLang, t, tc, TRANSLATED_AREAS } from "./index";

function files(dir: string): string[] {
  return readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    return statSync(p).isDirectory() ? files(p) : /\.tsx?$/.test(n) && !n.endsWith(".test.ts") ? [p] : [];
  });
}

describe("i18n", () => {
  it("übersetzt mit Platzhaltern und fällt auf Deutsch zurück", () => {
    const before = getLang();
    setLang("en");
    expect(t("{n} Tage", { n: 3 })).toBe("3 days");
    expect(t("Unbekannter Text {x}", { x: 1 })).toBe("Unbekannter Text 1");
    expect(tc("queue", "Wiederholen")).toBe("Retry");
    expect(tc("unbekannt", "Abbrechen")).toBe("Cancel");
    setLang("de");
    expect(t("{n} Tage", { n: 3 })).toBe("3 Tage");
    expect(tc("queue", "Wiederholen")).toBe("Wiederholen");
    setLang(before);
  });

  it("jeder t(\"…\")-Text in Dateien mit i18n-Import hat eine englische Übersetzung", () => {
    const missing: string[] = [];
    let scanned = 0;
    for (const f of files(join(__dirname, "../.."))) {
      const src = readFileSync(f, "utf8");
      if (f.includes("/i18n/") || !/import \{[^}]*\btc?\b[^}]*\} from "[^"]*i18n"/.test(src)) continue;
      scanned++;
      for (const m of src.matchAll(/\bt\(\s*"((?:[^"\\]|\\.)*)"/g)) {
        const key = JSON.parse(`"${m[1]}"`) as string;
        if (!(key in EN)) missing.push(`${f}: ${key}`);
      }
      for (const m of src.matchAll(/\btc\(\s*"(\w+)",\s*"((?:[^"\\]|\\.)*)"/g)) {
        const key = `${m[1]}::${JSON.parse(`"${m[2]}"`) as string}`;
        if (!(key in EN)) missing.push(`${f}: ${key}`);
      }
    }
    for (const a of TRANSLATED_AREAS) if (!(a in EN)) missing.push(`TRANSLATED_AREAS: ${a}`);
    expect(scanned).toBeGreaterThanOrEqual(10);
    expect(missing).toEqual([]);
  });

  it("Bereichsdateien widersprechen sich nicht", () => {
    const seen = new Map<string, [string, string]>();
    const bad: string[] = [];
    for (const [part, dict] of Object.entries(EN_PARTS)) {
      for (const [de, en] of Object.entries(dict)) {
        const prev = seen.get(de);
        if (prev && prev[1] !== en) bad.push(`${de}: ${prev[0]}="${prev[1]}" / ${part}="${en}"`);
        else if (!prev) seen.set(de, [part, en]);
      }
    }
    expect(bad).toEqual([]);
  });

  it("Platzhalter stimmen in beiden Sprachen überein", () => {
    const ph = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(",");
    const bad = Object.entries(EN).filter(([de, en]) => ph(de) !== ph(en)).map(([de]) => de);
    expect(bad).toEqual([]);
  });
});
