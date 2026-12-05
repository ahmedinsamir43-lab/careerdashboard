import { describe, expect, it } from "vitest";
import type { IvQuestion } from "@/lib/types";
import { downsample, encodeWav, toBase64, toMono } from "./audio";
import { fmtSeconds, isPrepared, placeholderCount, quoteCount, quoteForRef, scoreColor, speakingSeconds, starFilled } from "./iv";

const q = (p: Partial<IvQuestion>): IvQuestion => ({
  id: 1, application_id: 1, category: "situational", question: "?", hint: "", situation: "", task: "", action: "", result: "", answer: "",
  experience_id: null, source: "rule", language: "de", sort_order: 0, practiced: 0, last_score: null, created_at: "", updated_at: "", ...p,
});

describe("Interview-Hilfen", () => {
  it("bewertet den Vorbereitungsstand von Fragen", () => {
    expect(starFilled(q({ situation: "a", task: " ", action: "b" }))).toBe(2);
    expect(isPrepared(q({ situation: "a", task: "b", action: "c", result: "d" }))).toBe(true);
    expect(isPrepared(q({ situation: "a" }))).toBe(false);
    expect(isPrepared(q({ category: "motivation", situation: "a", task: "b", action: "c", result: "d" }))).toBe(false);
    expect(isPrepared(q({ category: "motivation", answer: "Weil …" }))).toBe(true);
  });

  it("schätzt Sprechzeit wie das Backend und formatiert sie", () => {
    expect(speakingSeconds("wort ".repeat(130))).toBe(60);
    expect(speakingSeconds("[Platzhalter: viele Worte hier] eins zwei")).toBe(1);
    expect([fmtSeconds(42.4), fmtSeconds(90), fmtSeconds(null)]).toEqual(["42 s", "1:30 min", "–"]);
    expect(placeholderCount("[Platzhalter: Name] und [Placeholder: x] [Hinweis]")).toBe(2);
    expect([scoreColor(80), scoreColor(60), scoreColor(10), scoreColor(null)]).toEqual(["var(--c-success)", "var(--c-warning)", "var(--c-danger)", "var(--c-subtle)"]);
  });

  it("löst KI-Belegkennungen auf Zitate auf", () => {
    const r = { sections: { business: [{ text: "A", source: 0 }, { text: "B", source: 1 }], news: [] } };
    expect(quoteForRef(r, "business2")).toEqual({ text: "B", source: 1 });
    expect(quoteForRef(r, "business9")).toBeNull();
    expect(quoteForRef(r, "x")).toBeNull();
    expect(quoteCount(r)).toBe(2);
  });
});

describe("WAV-Kodierung für whisper.cpp", () => {
  it("erzeugt 16-kHz-mono-PCM16 mit gültigem Kopf", () => {
    const wav = encodeWav(new Float32Array([0, 1, -1, 2]));
    const v = new DataView(wav.buffer);
    const tag = (o: number) => String.fromCharCode(...wav.subarray(o, o + 4));
    expect([tag(0), tag(8), tag(12), tag(36)]).toEqual(["RIFF", "WAVE", "fmt ", "data"]);
    expect([v.getUint16(20, true), v.getUint16(22, true), v.getUint32(24, true), v.getUint16(34, true), v.getUint32(40, true)]).toEqual([1, 1, 16000, 16, 8]);
    expect([v.getInt16(44, true), v.getInt16(46, true), v.getInt16(48, true), v.getInt16(50, true)]).toEqual([0, 32767, -32768, 32767]);
    expect(wav.length).toBe(52);
  });

  it("rechnet herunter, mittelt Kanäle und kodiert Base64", () => {
    const s = downsample(new Float32Array(48000).fill(0.5), 48000);
    expect(s.length).toBe(16000);
    expect(s[100]).toBeCloseTo(0.5);
    expect(() => downsample(new Float32Array(10), 8000)).toThrow();
    expect(Array.from(toMono([new Float32Array([1, 0]), new Float32Array([0, 0])]))).toEqual([0.5, 0]);
    expect(toBase64(new Uint8Array([77, 97, 110]))).toBe("TWFu");
  });
});
