# Live arbeiten und sicher speichern

## Vor dem ersten Schreibzugriff

1. Verwende ausschließlich den laufenden nativen Editor für das beauftragte Projekt.
   Der Designspace samt UFOs ist die Quelle; ein Import, statischer Font, Webfont, Testexport oder eine alte Kopie ist kein Ersatz.
   Keine weitere Instanz, kein Fenster, kein Öffnen einer anderen Datei ohne ausdrückliche Bitte.
   Nur ein schreibender Akteur zur Zeit.
2. Prüfe die vom Build angebotenen Werkzeuge und Schemas.
   Beim lokalen MCP-Server `runebender mcp --live` über `editor_sessions`, gegebenenfalls `editor_connect`, dann `project_info` und `editor_context` gehen.
   Alternativ lokal über `runebender sessions --json` ermitteln und `runebender agent call --help` für den vorhandenen Build prüfen; die Sitzung explizit auswählen.
   Der Dateiserver `--font` und eine neue Headless-Sitzung sind **nicht** die laufende Sitzung.
   Keine privaten Zugangsdaten oder Verbindungsdateien auslesen, kopieren oder in Berichte übernehmen.
3. Vergleiche Projekt, Dokumentgeneration (`document_epoch`), Dokumentrevision, Quellen, aktuelle Zeichenebene, Achsenposition, Modus, Auswahl und aktive Geste.
   Lies mit `glyph_inventory` alle Seiten über `next_offset` (im Pilot standardmäßig 128, höchstens 256), auch grüne und unkodierte Einträge.
   Vergleiche `read_glyph` und `analyze_glyph` je Quelle.
   Nimm Quellen-, Glyphen- und Punkt-IDs immer aus der aktuellen Antwort, nie aus einer anderen Sitzung oder einem anderen Master.
4. Prüfe **Quelle und Achsenwert und „Editing“**.
   `source_id` kann noch den zuletzt aktiven Master nennen, obwohl der Regler z. B. auf 505,43 steht.
   Auch ein Regler bei 600 mit aktiver Regular-Quelle kann nur eine schreibgeschützte Vorschau sein.
   Wenn Select Klicks abfängt, zuerst diese Verwechslung ausschließen.
   Bei absichtlich gewählter Zwischenansicht nicht eigenmächtig auf einen Master springen.
5. Halte vor Änderungen eine verifizierte, private Sicherung der Projektdateien einschließlich aller referenzierten Quellen und des betroffenen Live-Stands getrennt vom Original vor.
   Vergleiche Live- und Dateistand mit derselben Leselogik: Vordergrund, Anker, Komponenten, Metriken, Codes, Markierungen, Notizen und sonstige Metadaten.
   Abweichende Roh-Hashes können auf Serialisierung beruhen; prüfe semantische Unterschiede, ohne Dateien neu zu schreiben.
   Eine Dateikopie sichert keine ungespeicherte Zeichnung.
   Bei nicht abgesicherter Fremdarbeit, Konflikt, laufender Geste, Schreibpause, Stopp oder unklarem Ziel keine Mutation.

## Direkt in den Vordergrund

Ein ausdrücklicher Auftrag zur Glyphenbearbeitung deckt die inhaltliche Umsetzung ab.
Keine zweite Zustimmung für denselben Umfang anfordern.
Die technische Autorisierung des Editors bleibt davon getrennt.
Ein grüner Master dient als geschützte Vorlage, schließt aber nicht pauschal alle anderen Quellen derselben Glyphe aus.
Keine Freigabe aus einer Farbe ableiten und keine Markierung entfernen, um eine Sperre zu umgehen.

- Berechne und prüfe die Geometrie isoliert; ändere nur die beauftragten Punkte des echten Wurzel-Vordergrunds (`public.default` im UFO).
  Verwende die vom Live-Host gelieferte Ebenenkennung, nicht blind den UFO-Namen.
  Bei vorhandener Struktur ist `agent_apply` je Quelle mit `set_point` der passende Weg.
  Kein Ersetzen aller Konturen als Abkürzung, keine Vorschlagsebene, kein Experiment und kein Compare-/Review-Panel.
- Im geprüften Schema: `expected_document_epoch`, `actor`, eindeutiger `operation_key`, `authorization` nur bei Auftrag auf `user-approved`, `source`, `history_name`, `edits`.
  Pro `edits`-Eintrag hat `target` die Felder `glyph`, `glyph_id`, `layer`, `expected_revision`; `operations` enthält `op: set_point`, `point_id`, `x`, `y` mit absoluten Koordinaten.
  Abhängige Lesezugriffe über passende `reads` absichern.
  Frische Dokumentrevision vor dem Senden prüfen, nicht ungeprüft ein zusätzliches Feld senden.
  Im Pilot konservativ höchstens 256 Operationen pro Auftrag; an Glyphengrenzen trennen und aktuelle Grenzen beachten.
  Verschiedene Aufträge sind keine gemeinsame Transaktion.
- `editor_approval_pending` oder eine native Autorisierungsanforderung heißt: noch nicht übernommen.
  Die Anwendung kann eine einmalige Freigabe im Fußbereich verlangen.
  Die Sperre nicht umgehen, nicht als fehlende inhaltliche Zustimmung darstellen und den Hinweis nicht wiederholen.
  Nach Freigabe nur dieselbe Anfrage in weiterhin gültigem Kontext fortsetzen.
  Bei veränderter Revision stoppen und neu lesen; kein blindes Überschreiben.
- Bei verlorener Antwort den Beleg mit `agent_receipt` für dieselbe Generation, denselben Akteur und Operationsschlüssel prüfen.
  Nur eine identische Anfrage mit identischem Schlüssel ist ein Wiederholungsversuch.
  Belege überleben das Schließen nicht; `agent_cancel` macht keine abgeschlossene Änderung rückgängig.
  Bei Teilübernahme die tatsächlich geänderten Quellen benennen, keine fremden Änderungen zurücksetzen.

## Nachweis und Speicherung

- Lies jede Zielzeichnung im Vordergrund erneut.
  Vergleiche Punktidentitäten und Koordinaten inklusive Griffe, Vorschub, Unicode, Markierungen, Ebenen, unbeteiligte Revisionen und die aktuelle Ansicht.
  Zeige das Resultat im normalen bearbeitbaren Master.
  Ein sichtbarer Beleg, ein Vorschlag oder eine externe Grafik ersetzt weder die Übernahme noch das Zurücklesen.
- Pink kennzeichnet im Pilot eine tatsächlich erarbeitete und geprüfte Zeichnung **pro Quelle**.
  Nur nach geltendem Auftrag markieren; `flag_glyph` setzt Pink und kann eine datierte Notiz ergänzen.
  Keine grüne Bewertung vergeben oder übermalen.
  Farbe allein beweist weder Aktualität noch eine Gewichtsdifferenz.
- Live-Aufrufe speichern keine Fontdatei.
  `saved:false` ist auch bei Lesezugriffen üblich und kein verlässliches Dirty-Flag.
  Nur im gedeckten Umfang über den regulären Speicherweg der laufenden Anwendung sichern, niemals unbemerkt fremde Änderungen mitspeichern.
  Offene UFOs nicht extern überschreiben, neu laden oder durch Prüffassungen ersetzen.
  Wenn Speichern nicht möglich oder unklar ist, „live übernommen, Speicherung nicht belegt“ melden.
- Nach dem Speichern alle betroffenen Vordergründe und Projektinformationen erneut mit der Platte abgleichen.
  Für eine Aussage zum gesamten Pilot alle 3 × 163 Zeichnungen sowie sonstige geänderte Dokumentdaten prüfen.
  Erst danach „gespeichert“ sagen; der Export ist eine weitere, unabhängige Prüfung.
- Nur wenn im Projekt auch der lokale Testbuild geändert wurde und ein Wechsel vorgesehen ist: bei nachweislich gesichertem Stand regulär schließen, das Prozessende prüfen und dasselbe Projekt in derselben Ansicht wiederherstellen.
  Kein paralleles Fenster.
  Für aktive Master `RUNEBENDER_MASTER` mit exaktem Stilnamen statt `RUNEBENDER_AXIS` verwenden und danach `source_id`, Gewicht und „Editing“ kontrollieren.
  Bei unbekanntem Speicherstand die Sitzung offen lassen.
