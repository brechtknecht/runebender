# Von der Referenz zur Gewichtszeichnung

## Den richtigen Vergleich wählen

Ein grünes Symbol beantwortet die Frage nach Form und optischem Gewicht in seinem Master.
Es belegt keine fertige Interpolation.
Im Pilot lagen etwa `arrow-left`, `switch-horizontal` und `yen` in allen drei Quellen bei einem Strichmedian von 19, `yuan` bei 18,5 und `alert-circle` bei 18,8.
Bestimme die Zunahme an tatsächlich ausgearbeiteten Verwandten mit vergleichbarer Dichte.
Vergleiche einfache und mehrteilige Figuren getrennt.
Definiere für jedes Motiv einige wiederholbare, zum jeweiligen Strich normale Schnitte außerhalb von Verzweigungen.
Miss neben der Dicke beide Kanten, Öffnungen, Weißfläche, Standlinie und Positionen der Kappen.

## Was der dritte Master leistet

Bei einem linearen, nicht umgerechneten `wght` genügt pro korrespondierendem Punkt einschließlich Griff:

```text
400 ≤ w ≤ 600:  P(w) = P400 + (w−400)/200 · (P600−P400)
600 < w ≤ 700:  P(w) = P600 + (w−600)/100 · (P700−P600)
```

Bei 500 liegt jeder Punkt in der Mitte von 400 und 600, bei 650 in der Mitte von 600 und 700.
Für andere Projekte zuerst Benutzer- in Designkoordinaten umrechnen und das tatsächliche Variationsmodell prüfen.
Die Mitte zweier Koordinaten ergibt nicht zwingend den Mittelwert zweier kürzester Kurvenabstände.
Mit nur 400 und 700 oder einer aus beiden linear erzeugten 600er-Zeichnung folgt jeder Punkt demselben Weganteil.
Ein globales Achsenmapping kann nicht gleichzeitig eine Außenkante festhalten und die Innenkante bewegen.
Eine historische sparse `{600}`-Ebene des `user-group`-Versuchs betraf nur diese Glyphe; sie ist kein vierter Master und kein Rezept für das heutige Projekt.

## Bewegung konstruieren

1. **Geschlossene Körper:** Identifiziere Außen- und Innenabschnitte funktional, auch wenn ein Maskenschnitt beide verbindet.
   Vergleiche außen von 400 nach 600 alle Koordinaten inklusive Kontrollpunkten auf Identität, ausgenommen dokumentierte Maskenenden.
   Nimm innen die volle Zunahme auf.
   Von 600 nach 700 wächst außen die weitere Zunahme; halte innen nach Möglichkeit die 600er-Form.
   Prüfe kleine Gegenradien und korrigiere nötigenfalls lokal, statt Löcher zu schließen.
2. **Einzelstriche:** Die Kanten eines Strichs der Breite `b` bewegen sich bei Zielbreite `b′` um `±d`, `d=(b′−b)/2`, entlang der Einheitsnormalen.
   Zu einer normierten Richtung `(u,v)` ist `(v,−u)` eine Normale.
   Eine auf beiden Achsen um `d` verschobene Diagonale wäre zu dick.
   Schneide versetzte Geraden neu und kontrolliere Mittellinie, optische Länge und Endkappen.
   Ein offener Strich im Motiv ist meist ein geschlossener Umriss im UFO.
3. **Bögen:** Bei unverändertem Zentrum `C` und kreisförmiger Konstruktion verschiebe Anker und Griffe gemeinsam mit `P′ = C + (P−C) · r′/r`.
   Prüfe an konkaven Kanten die Richtung des Radiuswechsels.
   Das Verfahren ist kein Parallelversatz einer beliebigen Bézierkurve.
   Bei glatten Anschlüssen mit rotierender Tangente halte möglichst `A−P = −k(B−P)` für die beiden Gegenhebel `A,B` am Anker `P` mit demselben positiven `k` in beiden Mastern.
   Dann bleibt diese lineare Beziehung auch dazwischen erhalten, solange kein Griff kollabiert.
4. **Ecken:** Bewahre die ursprüngliche Silhouette und runde gezielt.
   Für korrespondierende Innen-/Außenecken Runebender **Concentric**, für einzelne bestehende Ecken die native Radiusfunktion verwenden.
   Im Core heißen sie `round_selected_corners_concentric` und `round_selected_corners_to_radius`, nicht zwangsläufig so in MCP.
   Wähle die zur jeweiligen Ecke gehörenden Endpunkte nach erneuter Zuordnung aus.
   Prüfe Radius, Glättung, Paarzahl, tatsächliche Bewegungen, Tangenten und unveränderte Punktstruktur.
   Ungleiche Schenkelbreiten können eine konzentrische Ellipse erfordern.
   Unerwartet enge Paare (`tight_pairs`), falsche Paarungen, Radiusbegrenzungen oder Typwechsel gesondert klären.
   Wenn nötig die nativen Operationen auf einer gesicherten Prüffassung ausführen und nur die geprüften Koordinaten bestehender Punkte live übertragen.
   Ohne entsprechende Werkzeuge die fehlende native Ausführung benennen, keine Fremdrundung als nativ ausgeben.
5. **Masken:** Bei überlagerten Teilen nur die hintere Form am Schnitt zurückziehen.
   Miss die kürzeste Distanz zwischen den betroffenen Bézierabschnitten getrennt oben/unten und links/rechts.
   Prüfe, ob sich das nächstgelegene Segment verschiebt.
   Verwende weder BBox noch Knotenabstand als Ersatz und übertrage kein fixes Verhältnis auf alle Motive.
   Eine natürliche Öffnung wie beim Rückpfeil darf dagegen etwas kleiner werden.
6. **Metriken:** Außenmaße, Seitenabstände und Vorschub sind verschiedene Größen.
   Eine breitere Zeichnung rechtfertigt keinen größeren Vorschub.
   Erhalte die vorgefundenen Werte je Quelle, auch gebrochene Zahlen, Rundungen erst beim entsprechenden Export prüfen.

## Weight Growth im unterstützten Runebender-Build

Rechts in der Glyphenansicht folgt der Marker dem Gewichtsregler.
Blau unter der Nulllinie zeigt positive Zunahme nach innen, Orange darüber nach außen, jeweils relativ zu 400.
Angezeigt wird die typische Bewegung korrespondierender Kanten entlang ihrer Normalen als längengewichteter Median, keine absolute Strichstärke.
Beispiel: Bei 650 bedeuten +6 innen und +1,5 außen nicht, der Strich sei 7,5 Einheiten breit.

Eine geometrische Gruppe enthält Außenkontur und direkt eingeschlossene gegenläufige Innenkonturen.
Gleich gerichtete überlappende Teile bleiben eigene Formen.
Die Darstellung fasst Kurven nur zusammen, wenn beide Verläufe an allen abgetasteten Gewichten einschließlich Zwischenwerten bis auf 0,01 Einheiten übereinstimmen.
Eine fehlende Seite kann bei der Gruppierung einer ruhenden entsprechen; „–“ in der Einzelmessung heißt nicht gemessen.
Oben steht die gemeinsame Miniatur, **All Shapes** klappt darunter die Einzelkurven aus.
Punktauswahl filtert: zum Gesamtvergleich aufheben.
Beispiele: `qr-code` mit 18 Konturen, 15 Formen und zwei Diagrammen (4 + 11), `user` mit einem, `user-plus` mit zwei Diagrammen.
Das Panel liest die Geometrie, es bearbeitet keine Kurve.
Lokale Masken, Kappen, Schwerpunkt und Knicke separat nachmessen.
