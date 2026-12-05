import { createContext, useContext, useEffect, useRef, useState } from "react";
import { NodeViewWrapper, type ReactNodeViewProps } from "@tiptap/react";
import { Code2, ImageOff } from "lucide-react";
import { t } from "@/lib/i18n";

/** Liefert Objekt-URLs für Dokumentdateien (Bilder) anhand ihres Namens. */
export const AssetUrlContext = createContext<(name: string) => string | null>(() => null);

export function RawLatexView({ node, updateAttributes, selected, editor }: ReactNodeViewProps) {
  const ref = useRef<HTMLTextAreaElement>(null);
  const code = String(node.attrs.code ?? "");
  useEffect(() => {
    const el = ref.current;
    if (el) {
      el.style.height = "auto";
      el.style.height = `${el.scrollHeight}px`;
    }
  }, [code]);
  return (
    <NodeViewWrapper className={`raw-latex ${selected ? "is-selected" : ""}`} data-raw-latex="">
      <div className="raw-latex-label" contentEditable={false}>
        <Code2 size={12} /> {t("LaTeX (unverändert übernommen)")}
      </div>
      <textarea
        ref={ref}
        className="raw-latex-code"
        value={code}
        spellCheck={false}
        readOnly={!editor.isEditable}
        aria-label={t("LaTeX-Quelltext")}
        rows={1}
        onChange={(e) => updateAttributes({ code: e.target.value })}
        onKeyDown={(e) => e.stopPropagation()}
      />
    </NodeViewWrapper>
  );
}

export function RawInlineView({ node, updateAttributes, editor }: ReactNodeViewProps) {
  const [editing, setEditing] = useState(false);
  const code = String(node.attrs.code ?? "");
  return (
    <NodeViewWrapper as="span" className="raw-inline" title={t("LaTeX-Makro (wird unverändert übernommen) – Doppelklick zum Bearbeiten")}>
      {editing ? (
        <input
          autoFocus
          className="raw-inline-input"
          defaultValue={code}
          size={Math.max(4, code.length)}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === "Enter") {
              updateAttributes({ code: (e.target as HTMLInputElement).value });
              setEditing(false);
            } else if (e.key === "Escape") setEditing(false);
          }}
          onBlur={(e) => {
            updateAttributes({ code: e.target.value });
            setEditing(false);
          }}
        />
      ) : (
        <code onDoubleClick={() => editor.isEditable && setEditing(true)}>{code.trim() || "␣"}</code>
      )}
    </NodeViewWrapper>
  );
}

export function DocImageView({ node, updateAttributes, selected }: ReactNodeViewProps) {
  const resolve = useContext(AssetUrlContext);
  const src = resolve(String(node.attrs.src ?? ""));
  const width = Number(node.attrs.width ?? 40);
  return (
    <NodeViewWrapper className={`doc-image ${selected ? "is-selected" : ""}`} data-drag-handle="">
      {src ? (
        <img src={src} alt={String(node.attrs.src)} style={{ width: `${width}%` }} draggable={false} />
      ) : (
        <div className="doc-image-missing" contentEditable={false}>
          <ImageOff size={16} /> {t("Datei „{name}“ fehlt", { name: String(node.attrs.src) })}
        </div>
      )}
      {selected && (
        <div className="doc-image-tools" contentEditable={false}>
          <label>
            {t("Breite {n} %", { n: width })}
            <input type="range" min={10} max={100} step={5} value={width} onChange={(e) => updateAttributes({ width: Number(e.target.value) })} />
          </label>
        </div>
      )}
    </NodeViewWrapper>
  );
}
