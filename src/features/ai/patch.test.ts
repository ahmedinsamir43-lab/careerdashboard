import { describe, expect, it } from "vitest";
import { diffWords, toInsertContent } from "./patch";

describe("diffWords", () => {
  it("markiert Ersetzungen wortweise", () => {
    const d = diffWords("Ich habe drei Jahre Erfahrung.", "Ich habe 3 Jahre Erfahrung.");
    expect(d.filter((p) => p.kind === "del").map((p) => p.text.trim())).toEqual(["drei"]);
    expect(d.filter((p) => p.kind === "add").map((p) => p.text.trim())).toEqual(["3"]);
    expect(d.map((p) => (p.kind === "del" ? "" : p.text)).join("")).toBe("Ich habe 3 Jahre Erfahrung.");
  });
  it("gleicher Text ergibt keine Änderungen", () => {
    expect(diffWords("a b", "a b")).toEqual([{ kind: "same", text: "a b" }]);
  });
});

describe("toInsertContent", () => {
  it("fügt Text innerhalb eines Absatzes ohne Umbrüche ein und entfernt Steuerzeichen", () => {
    expect(toInsertContent("Zeile 1\nZeile\u0007 2", true)).toEqual({ type: "text", text: "Zeile 1 Zeile 2" });
  });
  it("erzeugt Absätze bei mehrteiliger Auswahl und interpretiert kein HTML", () => {
    const c = toInsertContent("<b>A</b>\n\nB", false) as { type: string; content?: { text: string }[] }[];
    expect(c).toHaveLength(2);
    expect(c[0].content?.[0].text).toBe("<b>A</b>");
  });
});
