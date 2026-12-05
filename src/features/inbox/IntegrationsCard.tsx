/** Einstellungen → Integrationen (I1/I4): Google-Anbindung (optional), Regeln, automatischer Abgleich. */
import { KeyRound, Link2, Mail, Unlink } from "lucide-react";
import { Fragment, useEffect, useState, type ReactNode } from "react";
import { api } from "@/lib/api";
import { fmtDateTime } from "@/lib/domain/format";
import { useData } from "@/lib/useData";
import { mutate, useApp } from "@/store";
import { Badge, Button, Card, CardHeader, Field, Input, LabeledSwitch, Select } from "@/components/ui";
import { t, tc } from "@/lib/i18n";
import { SETTING_AUTO_STATUS, SETTING_AUTO_SYNC, SETTING_SHOW_ALERT_IMPORT } from "./sync";

/** Setzt in einen übersetzten Satz Elemente (z. B. Hervorhebungen) für `{name}`-Platzhalter ein. */
export function rich(text: string, nodes: Record<string, ReactNode>): ReactNode[] {
  return text.split(/\{(\w+)\}/).map((p, i) => (i % 2 ? <Fragment key={i}>{nodes[p]}</Fragment> : p));
}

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
    if (r) toast("success", t("Verbunden mit {email}", { email: r.email }));
  };

  return (
    <Card className="col-span-2" data-testid="integrations-card">
      <CardHeader title={t("Integrationen: Gmail & Google Kalender (optional)")} icon={<Mail className="size-4" />}
        subtitle={t("Ohne Konto: E-Mails als .eml importieren/einfügen, Termine lokal oder per ICS. Mit Konto: Abruf bewerbungsrelevanter E-Mails, Versand freigegebener Antworten, Kalenderabgleich.")} />
      <div className="grid gap-5 px-5 pb-5 lg:grid-cols-2">
        <div className="space-y-3 text-[0.857rem]">
          {!g ? null : account ? (
            <div className="space-y-2 rounded-xl border border-line p-3" data-testid="google-account">
              <div className="flex items-center gap-2">
                <Badge color={account.status === "connected" ? "var(--c-success)" : "var(--c-danger)"}>{account.status === "connected" ? t("verbunden") : tc("status", "Fehler")}</Badge>
                <b className="truncate">{account.email}</b>
                <Button size="sm" variant="ghost" className="ml-auto" onClick={() => void mutate(() => api.googleDisconnect(account.id), t("Verbindung getrennt, Zugriff bei Google widerrufen"))}><Unlink className="size-3.5" />{t("Trennen")}</Button>
              </div>
              {account.last_error && <p className="text-[0.786rem] text-danger">{account.last_error}</p>}
              <p className="text-[0.75rem] text-muted">{t("E-Mail-Abruf: {mail} · Kalender: {calendar}", { mail: account.last_sync_at ? fmtDateTime(account.last_sync_at) : t("noch nie"), calendar: account.last_calendar_sync_at ? fmtDateTime(account.last_calendar_sync_at) : t("noch nie") })}</p>
              <p className="text-[0.75rem] text-subtle">{t("Trennen widerruft den Zugriff bei Google und löscht die Tokens aus dem Windows-Anmeldeinformationsspeicher. Lokale E-Mails und Termine bleiben erhalten.")}</p>
            </div>
          ) : g.client_configured ? (
            <div className="space-y-2">
              <p className="flex items-center gap-1.5"><KeyRound className="size-4 text-success" />{t("Client hinterlegt ({hint})", { hint: g.client_id_hint ?? "" })}</p>
              <div className="flex flex-wrap gap-2">
                <Button variant="primary" loading={connecting} onClick={() => void connect()}><Link2 className="size-4" />{t("Mit Google verbinden")}</Button>
                {connecting && <Button variant="ghost" onClick={() => void api.googleCancelConnect()}>{t("Abbrechen")}</Button>}
                <Button variant="ghost" onClick={() => void mutate(() => api.googleClearClient(), t("Client-Daten entfernt"))}>{t("Client entfernen")}</Button>
              </div>
              {connecting && <p className="text-[0.786rem] text-muted">{t("Browser geöffnet – bitte dort anmelden und Zugriff erlauben (max. 5 Minuten).")}</p>}
            </div>
          ) : (
            <form className="space-y-2" onSubmit={(e) => { e.preventDefault(); void mutate(() => api.googleSetClient(clientId, secret), t("Client-Daten sicher gespeichert")); }}>
              <Field label={t("OAuth-Client-ID (Typ „Desktop-App“)")}>{(id) => <Input id={id} value={clientId} onChange={(e) => setClientId(e.target.value)} placeholder="…apps.googleusercontent.com" autoComplete="off" />}</Field>
              <Field label={t("Client-Secret")} hint={t("Wird im Windows-Anmeldeinformationsspeicher abgelegt, nicht in der Datenbank.")}>{(id) => <Input id={id} type="password" value={secret} onChange={(e) => setSecret(e.target.value)} autoComplete="off" />}</Field>
              <Button type="submit" disabled={!clientId.trim() || !secret.trim()}><KeyRound className="size-4" />{t("Speichern")}</Button>
              {!g.keyring_available && <p className="text-[0.75rem] text-warning">{t("Schlüsselspeicher des Betriebssystems nicht verfügbar – Google-Anbindung nicht möglich.")}</p>}
            </form>
          )}
          {g?.mock && <p className="text-[0.75rem] text-warning">{t("Testmodus: lokale Google-Attrappe aktiv (CAREER_OS_GOOGLE_MOCK).")}</p>}

          <div className="space-y-2 border-t border-line pt-3">
            <LabeledSwitch checked={autoStatus} onChange={(v) => void mutate(() => api.settingsSet(SETTING_AUTO_STATUS, v), v ? t("Regel aktiviert") : t("Regel deaktiviert"))}
              label={t("Status automatisch aus E-Mails übernehmen (nur bei sicherer Erkennung ≥ 80 % und eindeutiger Zuordnung)")} />
            <LabeledSwitch checked={settings.data?.[SETTING_SHOW_ALERT_IMPORT] === true} onChange={(v) => void mutate(() => api.settingsSet(SETTING_SHOW_ALERT_IMPORT, v), t("Gespeichert"))}
              label={t("Manuellen Job-Alert-Import in Job Discovery anzeigen (standardmäßig aus)")} />
            <Field label={t("Automatischer Abgleich")} hint={t("Nur bei geöffnetem, sichtbarem Fenster; bei geschlossener App findet kein Abruf statt.")}>
              {(id) => (
                <Select id={id} value={autoSync} onChange={(e) => void mutate(() => api.settingsSet(SETTING_AUTO_SYNC, Number(e.target.value)), t("Gespeichert"))}>
                  <option value={0}>{t("aus (nur manuell)")}</option>
                  <option value={15}>{t("alle {n} Minuten", { n: 15 })}</option>
                  <option value={30}>{t("alle {n} Minuten", { n: 30 })}</option>
                  <option value={60}>{t("stündlich")}</option>
                </Select>
              )}
            </Field>
          </div>
        </div>

        <div className="space-y-2 text-[0.786rem] text-muted">
          <p className="font-medium text-fg">{t("Einrichtung (einmalig, kostenlos)")}</p>
          <ol className="list-decimal space-y-1 pl-5">
            <li>{rich(t("In der Google Cloud Console ein Projekt anlegen und die {gmail} sowie die {calendar} aktivieren."), { gmail: <b>Gmail API</b>, calendar: <b>Google Calendar API</b> })}</li>
            <li>{t("OAuth-Zustimmungsbildschirm: Typ „Extern“, dich selbst als Testnutzer eintragen.")}</li>
            <li>{rich(t("Anmeldedaten → OAuth-Client-ID → Anwendungstyp {type}. Client-ID und -Secret hier eintragen."), { type: <b>{t("„Desktop-App“")}</b> })}</li>
            <li>{t("„Mit Google verbinden“ – Anmeldung im Browser, Rückleitung an 127.0.0.1 (PKCE).")}</li>
          </ol>
          <p className="font-medium text-fg">{t("Berechtigungen (minimal)")}</p>
          <ul className="list-disc space-y-0.5 pl-5">
            <li>{t("gmail.readonly – nur Nachrichten, die zur eingeschränkten Suche passen (Bewerbungsbegriffe, Firmen deiner Bewerbungen; letzte 30 Tage beim ersten Abruf, max. 200 je Abruf). Job-Alerts werden nicht abgefragt.")}</li>
            <li>{t("gmail.send – nur freigegebene Entwürfe, einzeln per Klick.")}</li>
            <li>{t("calendar.events – eigene Termine hochladen, fremde Termine (60 Tage) schreibgeschützt anzeigen.")}</li>
          </ul>
          <p className="font-medium text-fg">{t("Grenzen")}</p>
          <ul className="list-disc space-y-0.5 pl-5">
            <li>{t("Im Google-Modus „Testing“ laufen Zugriffe nach 7 Tagen ab → dann erneut verbinden (laut Google-Dokumentation; nicht live geprüft).")}</li>
            <li>{t("Anhänge werden nicht heruntergeladen (nur Name/Typ/Größe).")}</li>
            <li>{t("Bei geschlossener App: kein Abruf, keine Erinnerungen. Termine im Google Kalender erinnern weiterhin über Google.")}</li>
          </ul>
        </div>
      </div>
    </Card>
  );
}
