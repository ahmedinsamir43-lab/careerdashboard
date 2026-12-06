/** Hilfen für KI-Vorschläge als Patch (D12): Wortdiff und sichere Einfügeinhalte für Tiptap. */

export type DiffPart = { kind: "same" | "add" | "del"; text: string };

const tokenize = (s: string) => s.match(/\s+|[^\s]+/g) ?? [];

/** Wortweiser Diff (LCS). Bei sehr langen Texten Fallback auf „alles ersetzt“. */
export function diffWords(a: string, b: string): DiffPart[] {
  const x = tokenize(a);
  const y = tokenize(b);
  if (x.length * y.length > 400_000) return [{ kind: "del", text: a }, { kind: "add", text: b }].filter((p) => p.text) as DiffPart[];
  const m = x.length;
  const n = y.length;
  const dp: Uint16Array[] = Array.from({ length: m + 1 }, () => new Uint16Array(n + 1));
  for (let i = m - 1; i >= 0; i--) for (let j = n - 1; j >= 0; j--) dp[i][j] = x[i] === y[j] ? dp[i + 1][j + 1] + 1 : Math.max(dp[i + 1][j], dp[i][j + 1]);
  const out: DiffPart[] = [];
  const push = (kind: DiffPart["kind"], text: string) => {
    const last = out[out.length - 1];
    if (last && last.kind === kind) last.text += text;
    else out.push({ kind, text });
  };
  let i = 0;
  let j = 0;
  while (i < m && j < n) {
    if (x[i] === y[j]) {
      push("same", x[i]);
      i++;
      j++;
    } else if (dp[i + 1][j] >= dp[i][j + 1]) push("del", x[i++]);
    else push("add", y[j++]);
  }
  while (i < m) push("del", x[i++]);
  while (j < n) push("add", y[j++]);
  return out;
}

type PmJson = { type: string; text?: string; content?: PmJson[] };

/**
 * Einfügeinhalt als ProseMirror-JSON (nie als HTML → kein Markup aus KI-Antworten).
 * Innerhalb eines Absatzes: reiner Text; über mehrere Absätze: ein Absatz je Zeile.
 */
export function toInsertContent(text: string, singleBlock: boolean): PmJson | PmJson[] {
  const clean = text.replace(/\r\n?/g, "\n").replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f]/g, "").trim();
  if (singleBlock) return { type: "text", text: clean.replace(/\s*\n+\s*/g, " ") };
  return clean.split(/\n+/).map((line) => (line.trim() ? { type: "paragraph", content: [{ type: "text", text: line.trim() }] } : { type: "paragraph" }));
}
