/** Einstellungen → Integrationen (I1/I4): Google-Anbindung (optional), Regeln, automatischer Abgleich. */
import { KeyRound, Link2, Mail, Unlink } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "@/lib/api";
import { fmtDateTime } from "@/lib/domain/format";
import { useData } from "@/lib/useData";
import { mutate, useApp } from "@/store";
import { Badge, Button, Card, CardHeader, Field, Input, LabeledSwitch, Select } from "@/components/ui";
import { SETTING_AUTO_STATUS, SETTING_AUTO_SYNC, SETTING_SHOW_ALERT_IMPORT } from "./sync";

export function IntegrationsCard() {
  const status = useData(() => api.googleStatus(), []);
  const settings = useData(() => api.settingsGetAll(), []);
  const toast = useApp((s) => s.toast);
  const [clientId, setClientId] = useState("");
  const [secret, setSecret] = useState("");
  const [connecting, setConnecting] = useState(false);
  const g = status.data;
  const account = g?.accounts[0];
  const autoStatus = settings.data?.[SETTING_AUTO_STATUS] === true;
  const autoSync = Number(settings.data?.[SETTING_AUTO_SYNC] ?? 0);
  useEffect(() => {
    if (g?.client_configured) {
      setClientId("");
      setSecret("");
    }
  }, [g?.client_configured]);

  const connect = async () => {
    setConnecting(true);
    const r = await mutate(() => api.googleConnect());
    setConnecting(false);
    if (r) toast("success", `Verbunden mit ${r.email}`);
  };

  return (
    <Card className="col-span-2" data-testid="integrations-card">
      <CardHeader title="Integrationen: Gmail & Google Kalender (optional)" icon={<Mail className="size-4" />}
        subtitle="Ohne Konto: E-Mails als .eml importieren/einfügen, Termine lokal oder per ICS. Mit Konto: Abruf bewerbungsrelevanter E-Mails, Versand freigegebener Antworten, Kalenderabgleich." />
      <div className="grid gap-5 px-5 pb-5 lg:grid-cols-2">
        <div className="space-y-3 text-[0.857rem]">
          {!g ? null : account ? (
            <div className="space-y-2 rounded-xl border border-line p-3" data-testid="google-account">
              <div className="flex items-center gap-2">
                <Badge color={account.status === "connected" ? "var(--c-success)" : "var(--c-danger)"}>{account.status === "connected" ? "verbunden" : "Fehler"}</Badge>
                <b className="truncate">{account.email}</b>
                <Button size="sm" variant="ghost" className="ml-auto" onClick={() => void mutate(() => api.googleDisconnect(account.id), "Verbindung getrennt, Zugriff bei Google widerrufen")}><Unlink className="size-3.5" />Trennen</Button>
              </div>
              {account.last_error && <p className="text-[0.786rem] text-danger">{account.last_error}</p>}
              <p className="text-[0.75rem] text-muted">E-Mail-Abruf: {account.last_sync_at ? fmtDateTime(account.last_sync_at) : "noch nie"} · Kalender: {account.last_calendar_sync_at ? fmtDateTime(account.last_calendar_sync_at) : "noch nie"}</p>
              <p className="text-[0.75rem] text-subtle">Trennen widerruft den Zugriff bei Google und löscht die Tokens aus dem Windows-Anmeldeinformationsspeicher. Lokale E-Mails und Termine bleiben erhalten.</p>
            </div>
          ) : g.client_configured ? (
            <div className="space-y-2">
              <p className="flex items-center gap-1.5"><KeyRound className="size-4 text-success" />Client hinterlegt ({g.client_id_hint})</p>
              <div className="flex flex-wrap gap-2">
                <Button variant="primary" loading={connecting} onClick={() => void connect()}><Link2 className="size-4" />Mit Google verbinden</Button>
                {connecting && <Button variant="ghost" onClick={() => void api.googleCancelConnect()}>Abbrechen</Button>}
                <Button variant="ghost" onClick={() => void mutate(() => api.googleClearClient(), "Client-Daten entfernt")}>Client entfernen</Button>
              </div>
              {connecting && <p className="text-[0.786rem] text-muted">Browser geöffnet – bitte dort anmelden und Zugriff erlauben (max. 5 Minuten).</p>}
            </div>
          ) : (
            <form className="space-y-2" onSubmit={(e) => { e.preventDefault(); void mutate(() => api.googleSetClient(clientId, secret), "Client-Daten sicher gespeichert"); }}>
              <Field label="OAuth-Client-ID (Typ „Desktop-App“)">{(id) => <Input id={id} value={clientId} onChange={(e) => setClientId(e.target.value)} placeholder="…apps.googleusercontent.com" autoComplete="off" />}</Field>
              <Field label="Client-Secret" hint="Wird im Windows-Anmeldeinformationsspeicher abgelegt, nicht in der Datenbank.">{(id) => <Input id={id} type="password" value={secret} onChange={(e) => setSecret(e.target.value)} autoComplete="off" />}</Field>
              <Button type="submit" disabled={!clientId.trim() || !secret.trim()}><KeyRound className="size-4" />Speichern</Button>
              {!g.keyring_available && <p className="text-[0.75rem] text-warning">Schlüsselspeicher des Betriebssystems nicht verfügbar – Google-Anbindung nicht möglich.</p>}
            </form>
          )}
          {g?.mock && <p className="text-[0.75rem] text-warning">Testmodus: lokale Google-Attrappe aktiv (CAREER_OS_GOOGLE_MOCK).</p>}

          <div className="space-y-2 border-t border-line pt-3">
            <LabeledSwitch checked={autoStatus} onChange={(v) => void mutate(() => api.settingsSet(SETTING_AUTO_STATUS, v), v ? "Regel aktiviert" : "Regel deaktiviert")}
              label="Status automatisch aus E-Mails übernehmen (nur bei sicherer Erkennung ≥ 80 % und eindeutiger Zuordnung)" />
            <LabeledSwitch checked={settings.data?.[SETTING_SHOW_ALERT_IMPORT] === true} onChange={(v) => void mutate(() => api.settingsSet(SETTING_SHOW_ALERT_IMPORT, v), "Gespeichert")}
              label="Manuellen Job-Alert-Import in Job Discovery anzeigen (standardmäßig aus)" />
            <Field label="Automatischer Abgleich" hint="Nur bei geöffnetem, sichtbarem Fenster; bei geschlossener App findet kein Abruf statt.">
              {(id) => (
                <Select id={id} value={autoSync} onChange={(e) => void mutate(() => api.settingsSet(SETTING_AUTO_SYNC, Number(e.target.value)), "Gespeichert")}>
                  <option value={0}>aus (nur manuell)</option>
                  <option value={15}>alle 15 Minuten</option>
                  <option value={30}>alle 30 Minuten</option>
                  <option value={60}>stündlich</option>
                </Select>
              )}
            </Field>
          </div>
        </div>

        <div className="space-y-2 text-[0.786rem] text-muted">
          <p className="font-medium text-fg">Einrichtung (einmalig, kostenlos)</p>
          <ol className="list-decimal space-y-1 pl-5">
            <li>In der Google Cloud Console ein Projekt anlegen und die <b>Gmail API</b> sowie die <b>Google Calendar API</b> aktivieren.</li>
            <li>OAuth-Zustimmungsbildschirm: Typ „Extern“, dich selbst als Testnutzer eintragen.</li>
            <li>Anmeldedaten → OAuth-Client-ID → Anwendungstyp <b>„Desktop-App“</b>. Client-ID und -Secret hier eintragen.</li>
            <li>„Mit Google verbinden“ – Anmeldung im Browser, Rückleitung an 127.0.0.1 (PKCE).</li>
          </ol>
          <p className="font-medium text-fg">Berechtigungen (minimal)</p>
          <ul className="list-disc space-y-0.5 pl-5">
            <li>gmail.readonly – nur Nachrichten, die zur eingeschränkten Suche passen (Bewerbungsbegriffe, Firmen deiner Bewerbungen; letzte 30 Tage beim ersten Abruf, max. 200 je Abruf). Job-Alerts werden nicht abgefragt.</li>
            <li>gmail.send – nur freigegebene Entwürfe, einzeln per Klick.</li>
            <li>calendar.events – eigene Termine hochladen, fremde Termine (60 Tage) schreibgeschützt anzeigen.</li>
          </ul>
          <p className="font-medium text-fg">Grenzen</p>
          <ul className="list-disc space-y-0.5 pl-5">
            <li>Im Google-Modus „Testing“ laufen Zugriffe nach 7 Tagen ab → dann erneut verbinden (laut Google-Dokumentation; nicht live geprüft).</li>
            <li>Anhänge werden nicht heruntergeladen (nur Name/Typ/Größe).</li>
            <li>Bei geschlossener App: kein Abruf, keine Erinnerungen. Termine im Google Kalender erinnern weiterhin über Google.</li>
          </ul>
        </div>
      </div>
    </Card>
  );
}
