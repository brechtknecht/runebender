# Konturen beurteilen, bevor Punkte bewegt werden

Prüfe alle beteiligten Quellen, auch geschützte Zeichnungen und unkodierte Komponentenbasen.
Mit nur einem Master lässt sich eine Zeichnung prüfen, nicht ihre Interpolationskompatibilität.
Berichte pro Befund Glyphe, Quelle, Kontur, Punkt oder Segment, Koordinaten und sichtbare Wirkung.
Nummeriere im Bericht Konturen ab 1 in gespeicherter Reihenfolge; kennzeichne technische Indizes ab 0 ausdrücklich.

## 1. Tatsächliche Topologie erfassen

- Verwende einen validierenden UFO-Reader mit PointPen für eine vollständige Prüfung.
  Erfasse getrennt direkte Umrisse, Komponenteninstanzen, leere Glyphen, Anker und Metadaten.
  Bewahre die Rohpunktfolge mit Off-Curves, eingehendem Segmenttyp, Glattmarken, Schließkante und erstem tatsächlichem On-Curve.
  Quadratische implizite Punkte gehören in die Geometrieauswertung, nicht in die gespeicherte Punktzahl.
- `move` am Anfang kennzeichnet einen offenen Pfad.
  Ein alleinstehender unbenannter `move` zeichnet nichts, kann jedoch Bounds und Seitenabstände verfälschen.
  Historische benannte Anker, offene Strichquellen und absichtlich leere Glyphen nicht pauschal löschen oder schließen.
- Prüfe aufeinanderfolgende On-Curves einschließlich der Schließkante auf exakte und fast identische Koordinaten.
  Protokolliere eine zur Präzision der Quelle passende Toleranz.
  Eine Null-Linie ist redundant; eine Kurve mit identischen Endpunkten kann eine echte Schleife bilden.
  Simuliere die Rundung des Zielformats und verifiziere sie im tatsächlichen Font.
  Kurze Segmente nicht allein ihrer Länge wegen entfernen.

## 2. Windung, Schachtelung und Komponenten

1. Bestimme die orientierte Fläche der Béziersegmente, beispielsweise mit `AreaPen`.
   Bei y nach oben ist die Fläche gegen den Uhrzeigersinn positiv.
   Fast null kann auf Selbstkreuzung hindeuten.
2. Prüfe Selbstkreuzungen, Berührungen und Überschneidungen **vor** der Schachtelung.
   Rechtecke dienen nur zur Vorauswahl.
   Bei einfachen, disjunkten Rändern ist die kleinste vollständig umschließende Kontur die direkte Mutter; teste gegen die Kurve, etwa mit `PointInsidePen`.
   Erzwinge bei Kreuzungen keine Schachtelung.
3. Für gewollte Löcher und darin liegende Inseln wechselt die Richtung je Ebene.
   UFO schreibt keine einzige globale Außenrichtung vor.
   Getrennte oder konstruktiv überlappende gleich gerichtete Formen sind nicht automatisch defekt.
   Prüfe die Nichtnullregel innen und im Rand: Windungszahl 0 ist leer, auch ±2 ist gefüllt.
   Gerade-Ungerade-Darstellung kann einen Fehler verdecken.
   Beim Export kann das Vorzeichen wechseln; die Füllung muss stimmen.
4. Prüfe Komponenten rekursiv mit vollständiger Transformation, ohne die Quelle zu zerlegen.
   Melde fehlende Basen, Zyklen, singuläre Matrizen und abweichende Reihenfolge oder Bezüge.
   Negative Determinante kehrt die Richtung um.
   Vor Änderungen an einer gemeinsamen Basis die Rolle jeder Instanz in ihrer Umgebung prüfen.

## 3. Korrespondenzen herstellen

Ordne zuerst nach Funktion, Schachtelung und Lage zu, dann nach gespeicherter Reihenfolge.
Vergleiche Richtung, Start, Anzahl, Punkt- und Segmentfolge, Anker, Griffe, Tangenten sowie Komponentenstruktur.
Eine Spitze muss mit derselben Spitze korrespondieren, nicht mit einem Schaftende.

Geschlossene UFO-Konturen sind zyklisch.
Führende Off-Curves können zum Schließsegment gehören; bei rein quadratischen Konturen ohne expliziten On-Curve ist ein impliziter Start zulässig.
Ein bestimmtes Extremum als Start ist keine Vorschrift.
Nach Richtungsabgleich bei kompatibler Typfolge zyklische Verschiebungen vergleichen, dafür Lage und Größe normalisieren.
Bei Symmetrie oder mehreren plausiblen Lösungen die markanten Anschlüsse ansehen, nicht automatisch rotieren.
Offene Pfade nicht zyklisch verschieben.
Abweichende Starts **zwischen verschiedenen Glyphen** sind höchstens eine Konventionsfrage.

Korrekturen nur auf Auftrag.
Beim Umkehren wandert der eingehende Segmenttyp zum neuen Endpunkt; Kontrollpunkte mit dem jeweiligen Segment neu zuordnen.
Eine umgekehrte Liste von XML-Zeilen genügt nicht.
Erhalte den geometrischen Start, außer wenn gerade er falsch zugeordnet war.
Punktzahländerungen, Konvertierung, Extrema und Überlappungsentfernung gemeinsam für alle Master planen.
Danach Quellen, Zwischenformen und Binärdatei neu prüfen.

## Diagnosebeispiele aus einem früheren Import

- **Nachgewiesener Defekt:** `candlestick-chart`, Konturen 2 und 4 liefen wie die Außenkonturen.
  Die Vorlage zeigte hohle Kerzen.
  Nach Umkehr nur der Innenkonturen war die Windungszahl im TTF innen 0 statt 2, an Rand und Docht weiter 1.
- **Schließkante:** `alert-triangle`, Kontur 3 hatte eine Null-Linie.
  Den Kurvenendpunkt an derselben Startposition erhalten, nicht die eingehende Kurve löschen.
  Bei `hashtag` kollabierten dagegen zwei kurze Geraden erst nach Ganzzahlrundung.
- **Absicht vor Reparatur klären:** `_part.checkmark` ist in `check-circle-semibold` ein Loch, in `verification-badge` eine gefüllte Insel.
  Die Basis erfüllt beide Rollen korrekt.
  Bei `sliders`, `wallet` und den beiden Balken in `user-plus` können gleich gerichtete Überlappungen gewollt sein.
  Prüfe die Füllung statt den automatischen Schnittstellenhinweis als Fehler zu übernehmen.
