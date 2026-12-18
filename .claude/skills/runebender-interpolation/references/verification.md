# Prüfverfahren: Quellen, Export und kleine Größen

## Werkzeuge starten

Die Python-Werkzeuge sind vom Editor unabhängig, kommunizieren nicht mit dem Netz und ändern keine Fontdatei.
Sie lesen nur den bereitgestellten **Dateistand**.
Prüfe Eingaben aus unbekannter Herkunft isoliert.
Verwende eine vorhandene geeignete Python-Umgebung oder nach Freigabe eine projektfremde temporäre Umgebung.
Getestete Kombination: Python 3.14, FontTools 4.69.1, Shapely 2.2.0, Pillow 13.0.0, Brotli 1.2.1.
Pillow mit FreeType wird nur für die Rasterprüfung benötigt, Brotli nur zum Lesen von WOFF2.
Abhängigkeiten nicht global installieren.

Beispiele ab dem Skill-Verzeichnis, mit `python` aus einer geeigneten Umgebung.
Ersetze die Beispielpfade durch die tatsächlich bereitgestellten Dateien; verschiebe keine Quellen in den Skill.

```sh
python -B scripts/test_weights.py -v
python -B scripts/check_weights.py "sample/Family.designspace" frame
python -B scripts/check_weights.py "sample/SB-Symbols.designspace" users user-group --symbols --all-weights
python -B scripts/check_weights.py "sample/SB-Symbols.designspace" refresh refresh2 return pound moon --symbols --variable "sample/Variable.ttf"
python -B scripts/check_raster.py "sample/Variable.ttf" refresh refresh2 return pound moon --png "sample/sizes.png"
```

Wenn `uv` verfügbar und die Paketquelle zugelassen ist, geht der Selbsttest auch ohne dauerhafte Projektinstallation:

```sh
uv run --no-project --with fonttools==4.69.1 --with shapely==2.2.0 python -B scripts/test_weights.py -v
```

Für die anderen Aufrufe denselben Präfix bis `python` verwenden, bei Bedarf vor `python` um `--with pillow==13.0.0` bzw. `--with brotli==1.2.1` ergänzen.
Mit `--offline` direkt nach `uv run` nur den vorhandenen Cache verwenden.
Ohne Laufzeit, Pakete, Originalquellen oder Binärdatei offenlegen, was nur konzeptionell beurteilt wurde.

## Messergebnisse lesen

- `test_weights.py` prüft synthetische Rahmen, eine Startpunktrotation, einen Segmentwechsel, eine Null-Schließkante, falsche Windung und Kreuzung, ausbleibendes Wachstum sowie eine Kollision ausschließlich zwischen Mastern.
- `check_weights.py` prüft das enge lineare Profil 400/600/700 mit vier benannten Instanzpositionen.
  Es kontrolliert drei getrennte Hauptquellen mit gleicher Glyphenmenge, vorhandenen GLIF-Dateien und gleichen UPM.
  Nur die genannten Glyphen werden geometrisch geprüft.
  Der Startpunktvergleich untersucht zyklische Alternativen gleicher Typfolge auf kürzere Punktwege; er ist ein Hinweis, kein Beweis semantischer Zuordnung.
  Materiell andere Formen, abweichende Metadaten, Anker, Identitäten und Markierungen separat prüfen.
- 31 Stichproben werden immer berechnet; standardmäßig erscheinen vier Zeilen je Motiv.
  `--all-weights` zeigt alle.
  `advance` ist der Quellvorschub, `area` die gefüllte Fläche, `max_angle` die größte Abweichung an einer als glatt markierten Stelle, `angle_increase` die größte Zunahme am jeweils gleichen Punkt gegenüber Regular.
  Die Indizes in Fehlermeldungen beginnen bei 0.
  `STOP` bzw. ein Fehlerstatus bedeutet: untersuchen, keine Freigabe.
  `REVIEW` erfordert auch bei erfolgreichem Lauf eine Bewertung.
- Das Pilotprofil erwartet strikt wachsende gefüllte Fläche, stabile Windung und Schachtelung und keine zusätzlichen Knicke über 0,01° beim Vergleich auf Tausendstelgrad.
  Die ungerundete Überschreitung wird separat gemeldet.
  Beispiel `pound`: am ersten Punkt bei 490 etwa 0,010349°, gerundet 0,010°.
  Bei `refresh2` war ein großer Winkel bereits in Regular als glatt markiert; eine gleichbleibende Abweichung ist kein neuer Interpolationsfehler.
  Diese Schwellen sind keine universellen Gesetze.
  Bei `flag` die gewellte Kontur prüfen, wenn der strenge Zusatzwinkeltest anschlägt.
- `--symbols` ist nur für die dokumentierte Konturreihenfolge, Lage, Segmentstarts und 300 UPM geeignet.
  Prüfe diese Voraussetzungen anhand der Zeichnung; passende Punktzahlen alleine reichen nicht.
  Das Profil prüft feste vollständige Konturen von `moon`, `users` und `user-group`, nicht jede Teilkante einer Maske.
  Es erwartet wachsende Strichschnitte und nicht schrumpfende Maskenöffnungen.
  Beachte: Es misst die Werte, es erzwingt nicht jede Zahl der Referenztabelle.
  Bei neuer Topologie die lokalen Schnitte und Segmente neu bestimmen, nicht fremde Indizes wiederverwenden.

| Name | Reihenfolge der gemessenen `stroke`-Werte | Weitere Messungen in den Quellen |
| --- | --- | --- |
| `users`, `user-group` | Kopf oben | Hintere Schnittkanten zur vorderen Körperkontur, oben/unten, bei der Gruppe auch rechts |
| `refresh` | Oben, rechts, diagonal | Kopf zum freien Ende |
| `refresh2` | Oben, links, diagonal | Beide gegenüberliegenden Öffnungen |
| `return` | Schaft, Bogen, diagonal | Öffnung und Bogenabstand |
| `pound` | Stamm, Querstrich, Fuß | Oberer und unterer Freiraum |
| `moon` | Links, unten, konkav | Spitzenabstand, Gegenbogen und Weißfläche |

## Grenzen und ergänzende Prüfungen

Das Skript unterstützt geschlossene, nicht überlappende GLIF-Umrisse aus Geraden und gewöhnlichen Kubiken mit erstem On-Curve.
Es ist kein vollständiger UFO-Validator.
Komponenten, offene oder rein quadratische Quellen, absichtliche Überlappungen wie beim `user-plus`, mehrere Achsen, Mappings, Sonderregeln oder sparse Quellen benötigen eine separate Auswertung.
Prüfe auch auf zusätzliche Interpolationsdaten in Projekt und Glyphenbibliotheken.
Bei absichtlich konstanten Formen, zusammengesetzten Glyphen oder unbekannter Zeichenabsicht nicht die Zeichnung an den Prüfer anpassen.

Das Verfahren nähert jede Bézierkurve durch 96 Teilstrecken an.
Untersuche kritische Zwischenräume lokal feiner, auch zwischen den Gewichten, an denen ein Abstand minimal wird.
Prüfe die Position und Tangenten beider Ränder, Kappen, Achsen, lokale Weißräume, Überschneidungen, neu verschwindende Segmente und die Schließkante.
31 Stufen sind keine mathematische Garantie.
Vergleiche feste Griffe exakt und prüfe Symmetrie sowie erwartete Ausnahmen getrennt.

## Export unabhängig verifizieren

Nur auf einer isolierten, mit dem beabsichtigten Stand abgeglichenen Prüffassung und nur bei passendem Auftrag kompilieren.
Keine bestehenden Ausgaben ersetzen.
Prüfe die lokale CLI-Hilfe, Instanznamen und den Speicherort vorab.
Beispiel für den entsprechenden Runebender-Build, aus einem separaten Arbeitsverzeichnis:

```sh
runebender qa "SB-Symbols.designspace" --profile preflight
runebender compile "SB-Symbols.designspace" --source-names --out "Variable.ttf"
runebender compile "SB-Symbols.designspace" --source-names --out "Variable.woff2"
runebender compile "SB-Symbols.designspace" --source-names --instance Regular --out "Regular.ttf"
runebender compile "SB-Symbols.designspace" --source-names --instance Medium --out "Medium.ttf"
runebender compile "SB-Symbols.designspace" --source-names --instance Semibold --out "Semibold.ttf"
runebender compile "SB-Symbols.designspace" --source-names --instance Bold --out "Bold.ttf"
```

1. Notiere Eingabestand und Ausgabezuordnung.
   Verwende die exakten Instanznamen; normalisierte Koordinaten nicht mit Nutzergewichten verwechseln.
   Ein plausibler Dateiname, `fvar` oder erfolgreiches Kompilieren belegt keine korrekten Glyphen.
2. Übergib `--variable` getrennt für die variable TTF und WOFF2.
   Verlangt werden Quellnamen im `cmap`, gleiche UPM, richtige Achse, Instanzgewichte und höchstens 0,51 Einheiten Vorschubabweichung.
   Bei Produktionsnamen über die Codepunkte zuordnen und die Umbenennung separat prüfen.
   `export_area` wird aus dem tatsächlich interpolierten Binärfont berechnet.
   `boundary_delta` ist ein näherungsweiser Hausdorff-Abstand nach Vereinfachung der Ränder um 0,01 Einheiten, kein automatisches Toleranzurteil.
   Ungewöhnliche Differenzen an den betreffenden Stellen prüfen.
   Bei `--symbols` zusätzlich im Export: `refresh2` Abstand beider Formen über 20, `moon` Abstand der Ränder über 16 Einheiten.
3. Vergleiche selbstständig auch die vier statischen TTFs mit den entsprechenden variablen Instanzen.
   Kontrolliere Namen, Unicode, Vorschübe, Füllung, Windung, Löcher, optische Öffnungen und gerundete Koordinaten.
   Kubisch-zu-quadratische Konvertierung kann Punktzahlen und Richtung ändern.
   Verifiziere beabsichtigte Überlappungen mit Nichtnullfüllung und Proben in der Kreuzung und an allen Armen.
   Prüfe nicht nur Gesamtfläche oder BBox.
4. `check_raster.py` rastert aus der variablen TTF acht Muster je Glyphe über FreeType.
   Ohne `--png` bleibt alles im Speicher; mit der Option wird ausschließlich eine **neue** PNG angelegt.
   Lies die Spalten als Gewicht/Pixelgröße und beurteile das Bild bei 100 % ohne Nachskalierung.
   Prüfe getrennte Spitzen, verbleibende Schlitze, optische Dichte, Durchzeichnung und Rhythmus gegen die Referenzen.
   Bei 300 UPM ergeben 10 Einheiten rechnerisch 0,53 px bei 16 px und 0,67 px bei 20 px.
   Positive Vektorabstände allein sichern keine Lesbarkeit.
   Das Raster ist ein Prüfmittel, kein Ersatz für die echte Editoransicht.
