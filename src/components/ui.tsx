import * as RDialog from "@radix-ui/react-dialog";
import * as RMenu from "@radix-ui/react-dropdown-menu";
import * as RTooltip from "@radix-ui/react-tooltip";
import { t } from "@/lib/i18n";
import { cva, type VariantProps } from "class-variance-authority";
import clsx, { type ClassValue } from "clsx";
import { Loader2, Trash2, X } from "lucide-react";
import { forwardRef, useEffect, useId, useState, type ComponentProps, type ReactNode } from "react";
import { twMerge } from "tailwind-merge";

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

// --------------------------------------------------------------------------- Button

const buttonVariants = cva(
  "inline-flex items-center justify-center gap-2 whitespace-nowrap rounded-[10px] font-medium transition-colors disabled:pointer-events-none disabled:opacity-50 select-none",
  {
    variants: {
      variant: {
        primary: "bg-primary text-white hover:bg-primary-hover shadow-[0_6px_16px_-8px_var(--c-primary)]",
        secondary: "bg-elevated text-fg border border-line hover:border-line-strong hover:bg-hover",
        ghost: "text-muted hover:text-fg hover:bg-hover",
        danger: "bg-danger/15 text-danger hover:bg-danger/25",
        ai: "bg-ai/15 text-ai hover:bg-ai/25",
      },
      size: { sm: "h-8 px-3 text-[0.857rem]", md: "h-9 px-4 text-[0.929rem]", icon: "h-8 w-8", lg: "h-10 px-5" },
    },
    defaultVariants: { variant: "secondary", size: "md" },
  },
);

export interface ButtonProps extends ComponentProps<"button">, VariantProps<typeof buttonVariants> {
  loading?: boolean;
}

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
  { className, variant, size, loading, children, disabled, type = "button", ...props },
  ref,
) {
  return (
    <button ref={ref} type={type} className={cn(buttonVariants({ variant, size }), className)} disabled={disabled || loading} {...props}>
      {loading && <Loader2 className="size-4 animate-spin" />}
      {children}
    </button>
  );
});

// --------------------------------------------------------------------------- Formular

const fieldBase =
  "w-full rounded-[10px] border border-line bg-bg/60 px-3 text-[0.929rem] text-fg placeholder:text-subtle outline-none transition-colors focus:border-primary/70 focus:ring-2 focus:ring-primary/20 disabled:opacity-60";

export const Input = forwardRef<HTMLInputElement, ComponentProps<"input">>(function Input({ className, ...props }, ref) {
  return <input ref={ref} className={cn(fieldBase, "h-9", className)} {...props} />;
});

export const Textarea = forwardRef<HTMLTextAreaElement, ComponentProps<"textarea">>(function Textarea({ className, ...props }, ref) {
  return <textarea ref={ref} className={cn(fieldBase, "py-2 leading-relaxed min-h-20 resize-y", className)} {...props} />;
});

export const Select = forwardRef<HTMLSelectElement, ComponentProps<"select">>(function Select({ className, children, ...props }, ref) {
  return (
    <select ref={ref} className={cn(fieldBase, "h-9 pr-8 appearance-none bg-[length:16px] bg-[right_8px_center] bg-no-repeat", className)}
      style={{ backgroundImage: "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='%2394A3B8' stroke-width='2'%3E%3Cpath d='m6 9 6 6 6-6'/%3E%3C/svg%3E\")" }}
      {...props}>
      {children}
    </select>
  );
});

export function Field({ label, hint, children, className }: { label: string; hint?: ReactNode; children: (id: string) => ReactNode; className?: string }) {
  const id = useId();
  return (
    <div className={cn("flex flex-col gap-1.5", className)}>
      <label htmlFor={id} className="text-[0.786rem] font-medium text-muted">
        {label}
      </label>
      {children(id)}
      {hint && <p className="text-[0.75rem] text-subtle">{hint}</p>}
    </div>
  );
}

export function Switch({ checked, onChange, label }: { checked: boolean; onChange: (v: boolean) => void; label: string }) {
  return (
    <button type="button" role="switch" aria-checked={checked} aria-label={label} onClick={() => onChange(!checked)}
      className={cn("relative h-5 w-9 shrink-0 rounded-full transition-colors", checked ? "bg-primary" : "bg-line-strong")}>
      <span className={cn("absolute top-0.5 left-0.5 size-4 rounded-full bg-white shadow transition-transform", checked && "translate-x-4")} />
    </button>
  );
}

// --------------------------------------------------------------------------- Darstellung

/** Schalter mit sichtbarer Beschriftung */
export function LabeledSwitch(props: { checked: boolean; onChange: (v: boolean) => void; label: string }) {
  return (
    <label className="flex cursor-pointer items-center gap-2.5 text-[0.857rem]">
      <Switch {...props} />
      <span>{props.label}</span>
    </label>
  );
}

export function Card({ className, ...props }: ComponentProps<"div">) {
  return <div className={cn("rounded-[var(--radius-card)] border border-line bg-card shadow-card", className)} {...props} />;
}

export function CardHeader({ title, icon, action, subtitle }: { title: ReactNode; icon?: ReactNode; action?: ReactNode; subtitle?: ReactNode }) {
  return (
    <div className="flex items-start justify-between gap-3 px-5 pt-4 pb-2">
      <div className="min-w-0">
        <h3 className="flex items-center gap-2 text-[0.929rem] font-semibold">
          {icon && <span className="text-muted">{icon}</span>}
          {title}
        </h3>
        {subtitle && <p className="mt-0.5 text-[0.786rem] text-muted">{subtitle}</p>}
      </div>
      {action}
    </div>
  );
}

export function Badge({ className, color, children, ...props }: ComponentProps<"span"> & { color?: string }) {
  return (
    <span
      className={cn("inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[0.714rem] font-medium leading-none whitespace-nowrap", !color && "bg-hover text-muted", className)}
      style={color ? { background: `color-mix(in srgb, ${color} 16%, transparent)`, color } : undefined}
      {...props}>
      {children}
    </span>
  );
}

export function Progress({ value, color = "var(--c-primary)", className }: { value: number; color?: string; className?: string }) {
  return (
    <div className={cn("h-1 w-full overflow-hidden rounded-full bg-line-strong/60", className)} role="progressbar" aria-valuenow={Math.round(value * 100)} aria-valuemin={0} aria-valuemax={100}>
      <div className="h-full rounded-full transition-[width] duration-300" style={{ width: `${Math.min(100, Math.max(0, value * 100))}%`, background: color }} />
    </div>
  );
}

export function Spinner({ className }: { className?: string }) {
  return <Loader2 className={cn("size-4 animate-spin text-muted", className)} />;
}

export function EmptyState({ icon, title, children, action }: { icon?: ReactNode; title: string; children?: ReactNode; action?: ReactNode }) {
  return (
    <div className="flex flex-col items-center justify-center gap-2 px-6 py-10 text-center">
      {icon && <div className="mb-1 rounded-2xl bg-hover p-3 text-muted">{icon}</div>}
      <p className="font-medium">{title}</p>
      {children && <div className="max-w-sm text-[0.857rem] text-muted">{children}</div>}
      {action && <div className="mt-2">{action}</div>}
    </div>
  );
}

export function Kbd({ children }: { children: ReactNode }) {
  return <kbd className="rounded border border-line bg-hover px-1.5 py-0.5 font-mono text-[0.7rem] text-muted">{children}</kbd>;
}

// --------------------------------------------------------------------------- Dialoge

export function Dialog({
  open, onOpenChange, title, description, children, footer, className,
}: {
  open: boolean; onOpenChange: (o: boolean) => void; title: string; description?: string; children: ReactNode; footer?: ReactNode; className?: string;
}) {
  return (
    <RDialog.Root open={open} onOpenChange={onOpenChange}>
      <RDialog.Portal>
        <RDialog.Overlay className="fixed inset-0 z-40 bg-black/50 backdrop-blur-[2px] animate-fade-in" />
        <RDialog.Content
          className={cn("fixed top-1/2 left-1/2 z-50 flex max-h-[88vh] w-[min(640px,94vw)] -translate-x-1/2 -translate-y-1/2 flex-col rounded-2xl border border-line-strong bg-nav shadow-2xl animate-fade-in", className)}>
          <div className="flex items-start justify-between gap-4 border-b border-line px-6 py-4">
            <div>
              <RDialog.Title className="text-[1.071rem] font-semibold">{title}</RDialog.Title>
              {description ? <RDialog.Description className="mt-1 text-[0.857rem] text-muted">{description}</RDialog.Description> : <RDialog.Description className="sr-only">{title}</RDialog.Description>}
            </div>
            <RDialog.Close asChild>
              <Button variant="ghost" size="icon" aria-label={t("Schließen")}><X className="size-4" /></Button>
            </RDialog.Close>
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto px-6 py-5">{children}</div>
          {footer && <div className="flex justify-end gap-2 border-t border-line px-6 py-3">{footer}</div>}
        </RDialog.Content>
      </RDialog.Portal>
    </RDialog.Root>
  );
}

export function Drawer({ open, onOpenChange, title, children, header }: { open: boolean; onOpenChange: (o: boolean) => void; title: string; children: ReactNode; header?: ReactNode }) {
  return (
    <RDialog.Root open={open} onOpenChange={onOpenChange}>
      <RDialog.Portal>
        <RDialog.Overlay className="fixed inset-0 z-40 bg-black/40 animate-fade-in" />
        <RDialog.Content className="fixed top-0 right-0 bottom-0 z-50 flex w-[min(760px,96vw)] flex-col border-l border-line-strong bg-nav shadow-2xl animate-slide-in">
          <RDialog.Title className="sr-only">{title}</RDialog.Title>
          <RDialog.Description className="sr-only">{title}</RDialog.Description>
          {header}
          <div className="min-h-0 flex-1 overflow-y-auto">{children}</div>
        </RDialog.Content>
      </RDialog.Portal>
    </RDialog.Root>
  );
}

export const DrawerClose = RDialog.Close;

// --------------------------------------------------------------------------- Menüs & Tooltips

export const Menu = RMenu.Root;
export const MenuTrigger = RMenu.Trigger;

export function MenuContent({ children, align = "end", keepFocus }: { children: ReactNode; align?: "start" | "end" | "center"; /** Fokus nach dem Schließen nicht zum Auslöser zurückgeben (z. B. Editor) */ keepFocus?: boolean }) {
  return (
    <RMenu.Portal>
      <RMenu.Content align={align} sideOffset={6} onCloseAutoFocus={keepFocus ? (e) => e.preventDefault() : undefined} className="z-50 min-w-48 rounded-xl border border-line-strong bg-elevated p-1 shadow-2xl animate-fade-in">
        {children}
      </RMenu.Content>
    </RMenu.Portal>
  );
}

export function MenuItem({ children, onSelect, danger, disabled }: { children: ReactNode; onSelect?: () => void; danger?: boolean; disabled?: boolean }) {
  return (
    <RMenu.Item disabled={disabled} onSelect={onSelect}
      className={cn("flex cursor-default items-center gap-2 rounded-lg px-2.5 py-1.5 text-[0.857rem] outline-none data-[disabled]:opacity-40 data-[highlighted]:bg-hover", danger ? "text-danger" : "text-fg")}>
      {children}
    </RMenu.Item>
  );
}

export function MenuSeparator() {
  return <RMenu.Separator className="my-1 h-px bg-line" />;
}

export const TooltipProvider = RTooltip.Provider;

export function Tooltip({ content, children, side = "top" }: { content: ReactNode; children: ReactNode; side?: "top" | "right" | "bottom" | "left" }) {
  return (
    <RTooltip.Root delayDuration={300}>
      <RTooltip.Trigger asChild>{children}</RTooltip.Trigger>
      <RTooltip.Portal>
        <RTooltip.Content side={side} sideOffset={6} className="z-50 max-w-64 rounded-lg border border-line-strong bg-elevated px-2.5 py-1.5 text-[0.786rem] text-fg shadow-xl">
          {content}
        </RTooltip.Content>
      </RTooltip.Portal>
    </RTooltip.Root>
  );
}

// --------------------------------------------------------------------------- Tabs

export function Tabs<T extends string>({ value, onChange, items, className }: { value: T; onChange: (v: T) => void; items: { id: T; label: ReactNode }[]; className?: string }) {
  return (
    <div role="tablist" className={cn("inline-flex max-w-full flex-wrap gap-0.5 rounded-[10px] border border-line bg-bg/50 p-0.5", className)}>
      {items.map((it) => (
        <button key={it.id} role="tab" aria-selected={value === it.id} type="button" onClick={() => onChange(it.id)}
          className={cn("flex shrink-0 items-center gap-1.5 rounded-lg px-3 py-1 text-[0.857rem] whitespace-nowrap transition-colors", value === it.id ? "bg-elevated text-fg shadow-sm" : "text-muted hover:text-fg")}>
          {it.label}
        </button>
      ))}
    </div>
  );
}

// --------------------------------------------------------------------------- Zweistufiges Löschen

/** Löschen-Schaltfläche mit Bestätigung durch zweiten Klick (kein natives confirm(), das im WebView unzuverlässig ist). */
export function ConfirmDeleteButton({ onConfirm, label }: { onConfirm: () => void; label?: string }) {
  const [armed, setArmed] = useState(false);
  useEffect(() => {
    if (!armed) return;
    const timer = setTimeout(() => setArmed(false), 3000);
    return () => clearTimeout(timer);
  }, [armed]);
  return armed ? (
    <Button variant="danger" size="sm" onClick={() => { setArmed(false); onConfirm(); }} autoFocus>{t("Wirklich löschen?")}</Button>
  ) : (
    <Button variant="ghost" size="icon" aria-label={label ?? t("Löschen")} onClick={() => setArmed(true)}><Trash2 className="size-3.5" /></Button>
  );
}
