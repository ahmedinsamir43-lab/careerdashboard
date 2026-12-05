/** Einstellungen → GMX / WEB.DE (IMAP lesend, SMTP nur für freigegebene Entwürfe). Kein OAuth beim Anbieter:
 *  Anmeldung mit Konto- bzw. Anwendungspasswort, abgelegt im Windows-Anmeldeinformationsspeicher. */
import { AtSign, Link2, Unlink } from "lucide-react";
import { useState } from "react";
import { api } from "@/lib/api";
import { fmtDateTime } from "@/lib/domain/format";
import { useData } from "@/lib/useData";
import { mutate, useApp } from "@/store";
import { Badge, Button, Card, CardHeader, Field, Input } from "@/components/ui";

export function ImapCard() {
  const status = useData(() => api.imapStatus(), []);
  const toast = useApp((s) => s.toast);
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [busy, setBusy] = useState(false);
  const s = status.data;
  const domain = email.trim().toLowerCase().split("@")[1] ?? "";
  const preset = s?.presets.find((p) => p.domains.includes(domain));

  const connect = async () => {
    setBusy(true);
    const r = await mutate(() => api.imapConnect(email.trim(), password));
    setBusy(false);
    if (r) {
      setPassword("");
      setEmail("");
      toast("success", `Verbunden mit ${r.email} (${r.provider}) – Posteingang: ${r.messages} Nachrichten`);
    }
  };

  return (
    <Card className="col-span-2" data-testid="imap-card">
      <CardHeader title="E-Mail-Konto: GMX / WEB.DE (optional)" icon={<AtSign className="size-4" />}
        subtitle="Abruf bewerbungsrelevanter E-Mails per IMAP (nur lesend) und Versand freigegebener Antworten per SMTP. Kein Kalenderzugriff." />
      <div className="grid gap-5 px-5 pb-5 lg:grid-cols-2">
        <div className="space-y-3 text-[0.857rem]">
          {s?.accounts.map((a) => (
            <div key={a.id} className="space-y-2 rounded-xl border border-line p-3" data-testid="imap-account">
              <div className="flex items-center gap-2">
                <Badge color={a.status === "connected" ? "var(--c-success)" : "var(--c-danger)"}>{a.status === "connected" ? "verbunden" : "Fehler"}</Badge>
                <b className="truncate">{a.email}</b>
                <span className="text-[0.75rem] text-muted">{a.provider}</span>
                <Button size="sm" variant="ghost" className="ml-auto" onClick={() => void mutate(() => api.imapDisconnect(a.id), "Konto getrennt, Passwort gelöscht")}><Unlink className="size-3.5" />Trennen</Button>
              </div>
              {a.last_error && <p className="text-[0.786rem] text-danger">{a.last_error}</p>}
              <p className="text-[0.75rem] text-muted">Letzter Abruf: {a.last_sync_at ? fmtDateTime(a.last_sync_at) : "noch nie"}</p>
            </div>
          ))}
          {s && (
            <form className="space-y-2" data-testid="imap-form" onSubmit={(e) => { e.preventDefault(); void connect(); }}>
              <Field label="E-Mail-Adresse" hint={domain && !preset ? "Unterstützt: GMX- und WEB.DE-Adressen (feste Servervorgaben)." : preset ? `${preset.name}: IMAP ${preset.imap[0]}:${preset.imap[1]} (TLS) · SMTP ${preset.smtp[0]}:${preset.smtp[1]} (STARTTLS)` : undefined}>
                {(id) => <Input id={id} type="email" value={email} onChange={(e) => setEmail(e.target.value)} placeholder="name@gmx.de" autoComplete="off" />}
              </Field>
              <Field label="Passwort bzw. Anwendungspasswort" hint="Wird nach erfolgreicher Anmeldung im Windows-Anmeldeinformationsspeicher abgelegt, nicht in der Datenbank.">
                {(id) => <Input id={id} type="password" value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="off" />}
              </Field>
              <Button type="submit" variant="primary" loading={busy} disabled={!preset || !password || !s.keyring_available}><Link2 className="size-4" />Verbinden & prüfen</Button>
              {!s.keyring_available && <p className="text-[0.75rem] text-warning">Schlüsselspeicher des Betriebssystems nicht verfügbar – Anbindung nicht möglich.</p>}
              {preset && <p className="text-[0.75rem] text-muted">{preset.help}</p>}
            </form>
          )}
          {s?.mock && <p className="text-[0.75rem] text-warning">Testmodus: lokale IMAP-/SMTP-Attrappe aktiv (CAREER_OS_IMAP_MOCK).</p>}
        </div>
        <div className="space-y-2 text-[0.786rem] text-muted">
          <p className="font-medium text-fg">Einrichtung</p>
          <ol className="list-decimal space-y-1 pl-5">
            <li>Im Webmail unter Einstellungen → <b>POP3/IMAP Abruf</b> den Zugriff über externe Programme erlauben.</li>
            <li>Mit Zwei-Faktor-Anmeldung: ein <b>Anwendungspasswort</b> erstellen und hier verwenden.</li>
            <li>„Verbinden & prüfen“ meldet sich an und öffnet den Posteingang schreibgeschützt.</li>
          </ol>
          <p className="font-medium text-fg">Was passiert</p>
          <ul className="list-disc space-y-0.5 pl-5">
            <li>Nur lesend: Posteingang wird schreibgeschützt geöffnet, nichts wird als gelesen markiert, verschoben oder gelöscht.</li>
            <li>Eingeschränkte Suche wie bei Gmail: Bewerbungsbegriffe, Firmen deiner Bewerbungen; beim ersten Abruf 30 Tage, max. 200 je Abruf. Job-Alerts werden übersprungen.</li>
            <li>Versand nur freigegebener Entwürfe, einzeln per Klick, verschlüsselt (STARTTLS Pflicht).</li>
            <li>Verbindung ausschließlich zu den festen Servern des Anbieters (TLS-Zertifikat geprüft).</li>
          </ul>
          <p className="text-subtle">Serveradressen laut Anbieter-Hilfe; gegen die echten GMX-Server noch nicht live geprüft (nur gegen eine lokale Testattrappe).</p>
        </div>
      </div>
    </Card>
  );
}
