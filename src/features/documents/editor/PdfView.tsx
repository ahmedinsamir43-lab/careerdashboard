import { useEffect, useRef, useState } from "react";
import { Spinner } from "@/components/ui";
import { t } from "@/lib/i18n";

type PdfJs = typeof import("pdfjs-dist");
let pdfjsPromise: Promise<PdfJs> | null = null;

/** PDF.js wird erst bei Bedarf geladen (Lazy Loading, 8-GB-Ziel). */
export function loadPdfJs(): Promise<PdfJs> {
  pdfjsPromise ??= Promise.all([import("pdfjs-dist"), import("pdfjs-dist/build/pdf.worker.min.mjs?url")]).then(([lib, worker]) => {
    lib.GlobalWorkerOptions.workerSrc = worker.default;
    return lib;
  });
  return pdfjsPromise;
}

export interface PdfViewProps {
  /** PDF-Bytes des zuletzt erfolgreich kompilierten Dokuments */
  data: ArrayBuffer | null;
  zoom: number;
  /** Doppelklick auf Text im PDF → zugehörige Stelle im Editor markieren */
  onPickText?: (lineText: string, word: string) => void;
}

export function PdfView({ data, zoom, onPickText }: PdfViewProps) {
  const host = useRef<HTMLDivElement>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [pages, setPages] = useState(0);

  useEffect(() => {
    const el = host.current;
    if (!el || !data) return;
    let cancelled = false;
    let destroy: (() => void) | null = null;
    setBusy(true);
    setError(null);
    (async () => {
      const pdfjs = await loadPdfJs();
      // getDocument übernimmt den Puffer → Kopie übergeben
      const task = pdfjs.getDocument({ data: new Uint8Array(data.slice(0)) });
      destroy = () => void task.destroy();
      const doc = await task.promise;
      if (cancelled) return;
      const frag = document.createDocumentFragment();
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      for (let n = 1; n <= doc.numPages; n++) {
        const page = await doc.getPage(n);
        if (cancelled) return;
        const viewport = page.getViewport({ scale: zoom * (96 / 72) });
        const wrap = document.createElement("div");
        wrap.className = "pdf-page";
        wrap.style.width = `${viewport.width}px`;
        wrap.style.height = `${viewport.height}px`;
        wrap.dataset.page = String(n);
        const canvas = document.createElement("canvas");
        canvas.width = Math.floor(viewport.width * dpr);
        canvas.height = Math.floor(viewport.height * dpr);
        canvas.style.width = `${viewport.width}px`;
        canvas.style.height = `${viewport.height}px`;
        wrap.appendChild(canvas);
        await page.render({ canvas, viewport, transform: dpr !== 1 ? [dpr, 0, 0, dpr, 0, 0] : undefined }).promise;
        const text = document.createElement("div");
        text.className = "textLayer";
        text.style.setProperty("--total-scale-factor", String(viewport.scale));
        text.style.setProperty("--scale-factor", String(viewport.scale));
        wrap.appendChild(text);
        await new pdfjs.TextLayer({ textContentSource: page.streamTextContent(), container: text, viewport }).render();
        frag.appendChild(wrap);
        page.cleanup();
      }
      if (cancelled) return;
      el.replaceChildren(frag);
      setPages(doc.numPages);
    })()
      .catch((e: unknown) => !cancelled && setError(e instanceof Error ? e.message : String(e)))
      .finally(() => !cancelled && setBusy(false));
    return () => {
      cancelled = true;
      destroy?.();
    };
  }, [data, zoom]);

  if (!data) return null;
  return (
    <div className="relative">
      {busy && (
        <div className="absolute top-2 right-2 z-10 flex items-center gap-2 rounded-md bg-elevated px-2 py-1 text-[0.786rem] text-muted shadow">
          <Spinner className="size-3.5" /> {t("PDF wird gerendert")}
        </div>
      )}
      {error && <p className="p-4 text-[0.857rem] text-danger">{t("PDF konnte nicht angezeigt werden: {error}", { error })}</p>}
      <div
        ref={host}
        data-testid="pdf-pages"
        data-pages={pages}
        onDoubleClick={(e) => {
          const span = (e.target as HTMLElement).closest(".textLayer span");
          const word = window.getSelection()?.toString().trim() ?? "";
          if (span?.textContent && onPickText) onPickText(span.textContent, word);
        }}
      />
    </div>
  );
}
