import { describe, expect, it } from "vitest";
import { texToText } from "./cvtext";

describe("texToText", () => {
  it("entfernt Präambel, Befehle und Kommentare", () => {
    const t = texToText("\\documentclass{article}\n\\begin{document}\n\\section*{Berufserfahrung} % Kommentar\n\\textbf{Werkstudent} bei Muster GmbH \\\\ 2023--heute\n50\\% Reporting\n\\end{document}");
    expect(t).toContain("Berufserfahrung");
    expect(t).toContain("Werkstudent bei Muster GmbH");
    expect(t).toContain("50% Reporting");
    expect(t).not.toContain("Kommentar");
    expect(t).not.toContain("documentclass");
  });
});
