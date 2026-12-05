import { useEffect, useRef } from "react";
import { EditorState, Compartment, StateEffect, StateField, RangeSetBuilder } from "@codemirror/state";
import {
  EditorView, keymap, lineNumbers, highlightActiveLine, highlightActiveLineGutter, drawSelection, Decoration, type DecorationSet,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { StreamLanguage, syntaxHighlighting, defaultHighlightStyle, bracketMatching, HighlightStyle } from "@codemirror/language";
import { stex } from "@codemirror/legacy-modes/mode/stex";
import { autocompletion, completionKeymap, closeBrackets, type CompletionContext } from "@codemirror/autocomplete";
import { search, searchKeymap, highlightSelectionMatches } from "@codemirror/search";
import { tags } from "@lezer/highlight";
import { useApp } from "@/store";
import { t } from "@/lib/i18n";

const COMMON_MACROS = [
  "textbf{}", "textit{}", "emph{}", "underline{}", "href{}{}", "section{}", "section*{}", "subsection{}", "subsection*{}",
  "begin{itemize}", "begin{enumerate}", "begin{center}", "begin{tabularx}{\\linewidth}{XX}", "end{}", "item ", "newpage",
  "vspace{}", "hspace{}", "includegraphics[width=\\linewidth]{}", "usepackage{}", "newcommand{}{}", "renewcommand{}{}",
  "small", "large", "Large", "footnotesize", "noindent", "par", "linewidth", "textwidth", "color{}", "textcolor{}{}",
  "cvsection{}", "cvsubsection{}", "cventry{}{}{}{}",
];

function latexCompletions(extra: string[]) {
  const options = [...new Set([...extra.map((m) => `${m}{}`), ...COMMON_MACROS])].map((m) => ({
    label: `\\${m}`,
    apply: `\\${m}`,
    type: m.startsWith("begin") || m.startsWith("end") ? "keyword" : "function",
  }));
  return (ctx: CompletionContext) => {
    const word = ctx.matchBefore(/\\[A-Za-z*]*/);
    if (!word || (word.from === word.to && !ctx.explicit)) return null;
    return { from: word.from, options, validFor: /^\\[A-Za-z*]*$/ };
  };
}

const setErrorLines = StateEffect.define<number[]>();
const errorField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(deco, tr) {
    deco = deco.map(tr.changes);
    for (const e of tr.effects) {
      if (e.is(setErrorLines)) {
        const b = new RangeSetBuilder<Decoration>();
        const lines = [...new Set(e.value)].filter((l) => l >= 1 && l <= tr.state.doc.lines).sort((a, c) => a - c);
        for (const l of lines) {
          const line = tr.state.doc.line(l);
          b.add(line.from, line.from, Decoration.line({ class: "cm-error-line" }));
        }
        deco = b.finish();
      }
    }
    return deco;
  },
  provide: (f) => EditorView.decorations.from(f),
});

const texHighlight = HighlightStyle.define([
  { tag: tags.keyword, color: "#c084fc" },
  { tag: tags.tagName, color: "#60a5fa" },
  { tag: tags.bracket, color: "#94a3b8" },
  { tag: tags.comment, color: "#64748b", fontStyle: "italic" },
  { tag: tags.atom, color: "#f59e0b" },
  { tag: tags.number, color: "#34d399" },
  { tag: tags.string, color: "#34d399" },
]);

export interface SourceEditorHandle {
  gotoLine: (line: number) => void;
  findText: (text: string) => void;
}

export interface SourceEditorProps {
  value: string;
  onChange: (v: string) => void;
  readOnly?: boolean;
  errorLines?: number[];
  macros?: string[];
  handleRef?: (h: SourceEditorHandle | null) => void;
  ariaLabel?: string;
}

export function SourceEditor({ value, onChange, readOnly, errorLines, macros, handleRef, ariaLabel = t("LaTeX-Quelltext") }: SourceEditorProps) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;
  const theme = useApp((s) => s.theme);
  const themeComp = useRef(new Compartment());
  const roComp = useRef(new Compartment());

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    const v = new EditorView({
      parent: el,
      state: EditorState.create({
        doc: value,
        extensions: [
          lineNumbers(),
          highlightActiveLineGutter(),
          highlightActiveLine(),
          drawSelection(),
          history(),
          bracketMatching(),
          closeBrackets(),
          highlightSelectionMatches(),
          search({ top: true }),
          StreamLanguage.define(stex),
          syntaxHighlighting(texHighlight),
          syntaxHighlighting(defaultHighlightStyle, { fallback: true }),
          autocompletion({ override: [latexCompletions(macros ?? [])] }),
          keymap.of([...completionKeymap, ...searchKeymap, ...historyKeymap, ...defaultKeymap, indentWithTab]),
          EditorView.lineWrapping,
          errorField,
          EditorView.contentAttributes.of({ "aria-label": ariaLabel, spellcheck: "false" }),
          roComp.current.of(EditorState.readOnly.of(!!readOnly)),
          themeComp.current.of(cmTheme(theme)),
          EditorView.updateListener.of((u) => {
            if (u.docChanged) onChangeRef.current(u.state.doc.toString());
          }),
        ],
      }),
    });
    view.current = v;
    handleRef?.({
      gotoLine: (line) => {
        const l = v.state.doc.line(Math.min(Math.max(1, line), v.state.doc.lines));
        v.dispatch({ selection: { anchor: l.from, head: l.to }, scrollIntoView: true });
        v.focus();
      },
      findText: (text) => {
        const i = v.state.doc.toString().indexOf(text);
        if (i >= 0) {
          v.dispatch({ selection: { anchor: i, head: i + text.length }, scrollIntoView: true });
          v.focus();
        }
      },
    });
    return () => {
      handleRef?.(null);
      v.destroy();
      view.current = null;
    };
    // Editor nur einmal je Datei erzeugen
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [macros?.join(",")]);

  // Externe Änderungen übernehmen
  useEffect(() => {
    const v = view.current;
    if (v && v.state.doc.toString() !== value) v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: value } });
  }, [value]);

  useEffect(() => {
    view.current?.dispatch({ effects: setErrorLines.of(errorLines ?? []) });
  }, [errorLines, value]);

  useEffect(() => {
    view.current?.dispatch({ effects: [themeComp.current.reconfigure(cmTheme(theme)), roComp.current.reconfigure(EditorState.readOnly.of(!!readOnly))] });
  }, [theme, readOnly]);

  return <div ref={host} className="h-full min-h-0 overflow-hidden" data-testid="source-editor" />;
}

function cmTheme(theme: "dark" | "light") {
  return EditorView.theme(
    {
      "&": { backgroundColor: "var(--c-card)", color: "var(--c-text)", height: "100%" },
      ".cm-gutters": { backgroundColor: "var(--c-nav)", color: "var(--c-subtle)", border: "none" },
      ".cm-activeLine": { backgroundColor: "var(--c-hover)" },
      ".cm-activeLineGutter": { backgroundColor: "var(--c-hover)" },
      ".cm-cursor": { borderLeftColor: "var(--c-text)" },
      "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection": { backgroundColor: "rgb(52 120 246 / 0.3) !important" },
      ".cm-error-line": { backgroundColor: "rgb(239 68 68 / 0.15)" },
      ".cm-panels": { backgroundColor: "var(--c-nav)", color: "var(--c-text)" },
      ".cm-tooltip": { backgroundColor: "var(--c-elevated)", border: "1px solid var(--c-border-strong)" },
    },
    { dark: theme === "dark" },
  );
}
