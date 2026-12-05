import { describe, expect, it } from "vitest";
import { cleanTitle, deriveTitles, parseList, splitInput } from "./titles";

describe("Titelableitung", () => {
  it("bereinigt Gender- und Abschlusszusätze", () => {
    expect(cleanTitle("Data Analyst (m/w/d)")).toBe("Data Analyst");
    expect(cleanTitle("Wirtschaftsinformatiker (B.Sc.)")).toBe("Wirtschaftsinformatiker");
    expect(cleanTitle("Softwareentwickler*in")).toBe("Softwareentwickler");
  });

  it("ergänzt die jeweils andere Sprache", () => {
    const r = deriveTitles("Wirtschaftsinformatiker (B.Sc.) | Prozessmanager", ["Werkstudent Controlling", "Business Analyst"]);
    expect(r).toContainEqual({ title: "Prozessmanager", lang: "de" });
    expect(r).toContainEqual({ title: "Process Manager", lang: "en" });
    expect(r).toContainEqual({ title: "Working Student Controlling", lang: "en" });
    expect(r).toContainEqual({ title: "Business Informatics Specialist", lang: "en" });
    expect(r).toContainEqual({ title: "Business Analyst", lang: "en" });
    const en = deriveTitles("Software Developer", []);
    expect(en).toEqual([
      { title: "Softwareentwickler", lang: "de" },
      { title: "Software Developer", lang: "en" },
    ]);
  });

  it("dedupliziert und begrenzt", () => {
    const r = deriveTitles("Data Analyst | Data Analyst", ["data analyst"], 3);
    expect(r).toHaveLength(2); // Data Analyst (en) + Datenanalyst (de)
    expect(r.map((x) => x.title)).toContain("Datenanalyst");
  });

  it("Listen-Helfer", () => {
    expect(parseList('["a","b"]')).toEqual(["a", "b"]);
    expect(parseList("kaputt")).toEqual([]);
    expect(splitInput("Bielefeld, Gütersloh;\nPaderborn")).toEqual(["Bielefeld", "Gütersloh", "Paderborn"]);
  });
});
