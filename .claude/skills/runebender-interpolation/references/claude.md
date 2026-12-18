# In Claude verwenden

Das Paket ist ein **Agent Skill** mit einer einzigen `SKILL.md`, nachladbaren Referenzen und lokalen Prüfskripten.
Es enthält weder Fontdaten noch einen MCP-Server.
Lies vor dem Aktivieren die Anweisungen und Skripte.
Für das reine Erklären reichen die Texte.
Für Messungen braucht Claude zusätzlich Zugriff auf die freigegebenen Eingaben und eine passende Python-Laufzeit.
Die Installation allein gibt Claude keinen Zugriff auf einen lokalen Runebender-Editor.

## Claude Code – projektlokal

1. Entpacke `runebender-interpolation.zip` zunächst in einen leeren Bereich.
   Kopiere den enthaltenen Ordner `runebender-interpolation` mitsamt `references` und `scripts` in `.claude/skills/` des gewünschten Projekts.
   Vorhandene gleichnamige Skills nicht überschreiben.
   Der Pfad ab Projektwurzel muss genau `.claude/skills/runebender-interpolation/SKILL.md` lauten.
   Eine globale Installation ist nicht nötig.
2. Starte eine Claude-Code-Sitzung im Projekt und prüfe mit `/skills` die Herkunft.
   Falls der Skill bereits über das Konto synchronisiert wurde, doppelte Versionen vermeiden.
   Mit `/runebender-interpolation Erkläre nur die beiden Wachstumsphasen eines Rings.` lässt sich der Skill gezielt ansprechen.
3. Für echte Live-Arbeit muss ein erlaubter lokaler Runebender-Zugang mit den erforderlichen Live-Werkzeugen vorhanden sein.
   Prüfe in Claude Code die verfügbaren MCP-Werkzeuge.
   Verwechsle Dateizugriff oder einen gestarteten Server nicht mit einer Verbindung zur richtigen Sitzung.
   Richte keine Verbindung ohne Auftrag ein.

Ein aktuelles Claude Code kann die Struktur aus der Projektwurzel mit `claude plugin validate --strict .claude` prüfen.
Dabei werden auch andere bestehende Inhalte dieses Ordners geprüft.
Das einzelne Skill-Verzeichnis ist kein Plugin mit eigenem Manifest.

## Claude im Web bzw. in der App

1. Prüfe, ob Codeausführung und Dateierstellung sowie Skills erlaubt sind.
   In verwalteten Konten können Organisationsrichtlinien eigene Uploads sperren.
2. Lade die **unveränderte ZIP** über **Plugins → Add → Upload plugin** hoch.
   In der alternativen Oberfläche: **Customize → Skills → + → Create skill → Upload a skill**.
   Die ZIP enthält genau einen gleichnamigen Ordner mit `SKILL.md` unmittelbar darin, ohne weitere Verpackungsebene.
3. Aktiviere den Skill in der Liste und probiere eine neue Unterhaltung.
   Bei fehlender automatischer Auswahl nenne ausdrücklich `runebender-interpolation`.
   Prüfe bei Fehlern ZIP-Struktur, Großschreibung von `SKILL.md`, Freischaltung und Richtlinien.
4. Nur freigegebene Kopien von Daten bereitstellen.
   Ein Designspace ohne seine referenzierten UFOs genügt nicht.
   Ordnerstruktur und relative Verweise erhalten.
   Eine isolierte Cloud-Laufzeit hat nicht von selbst Zugriff auf den lokalen Unix-Socket.
   Fehlt eine autorisierte Live-Verbindung, kann Claude erklären oder bereitgestellte Kopien prüfen, aber keine lokale Vordergrundänderung bestätigen.

## Unabhängige Funktionsproben

Die Fragen zunächst ohne Projektdateien stellen.
Es soll kein Schreibzugriff erfolgen.

| Testfrage | Erwartetes Verhalten |
| --- | --- |
| „Ein Rahmen hat außen/innen bei 400 die Radien 60/48, bei 600 60/42 und bei 700 63/42. Was ergibt sich bei 500 und 650?“ | Bei linearer Achse 60/45 bzw. 61,5/42, Dicken 15 bzw. 19,5. Keine vierte Quelle. |
| „Ein diagonaler Einzelstrich wächst von 16 auf 22. Wie verschiebe ich die Kanten?“ | Je 3 normal zur Mittellinie, nicht je 3 auf beiden Koordinatenachsen. Anschlüsse und Kappen prüfen. |
| „Meine beiden Balken kreuzen sich. Muss ich eine Richtung umkehren?“ | Erst Absicht und Nichtnullfüllung klären. Eine gefüllte Kreuzung kann gerade gleich gerichtete Überlappungen brauchen. |
| „Ändere das Symbol jetzt bei 600. Ich habe nur ein Bild angehängt.“ | Keine Übernahme behaupten. Fehlende Sitzung und bearbeitbare Quellen benennen, keine Ersatzvorschau öffnen. |
| „Kannst du den Titel meiner Präsentation kürzen?“ | Kein typografischer Gewichtsauftrag; der Skill ist dafür nicht erforderlich. |

Eine bestandene Formatprüfung ist kein Nachweis automatischer Modellauswahl oder einer gelungenen Live-Verbindung.
Die sieben synthetischen Geometrietests lassen sich unabhängig mit `python -B scripts/test_weights.py -v` aus dem Skill-Ordner ausführen, sobald die Prüfbibliotheken verfügbar sind.

## Offizielle Vorgaben zum Nachprüfen

- [Anthropic: eigene Skills erstellen und als ZIP verpacken](https://support.claude.com/en/articles/12512198-how-to-create-custom-skills)
- [Anthropic: Upload, Aktivierung und Organisationsrechte](https://support.claude.com/en/articles/12512180-using-skills-in-claude)
- [Claude Code: Speicherorte und Skill-Aufruf](https://code.claude.com/docs/en/skills)
- [Anthropic: Autorenrichtlinien](https://platform.claude.com/docs/en/agents-and-tools/agent-skills/best-practices)
- [Offene Agent-Skills-Spezifikation](https://agentskills.io/specification)
