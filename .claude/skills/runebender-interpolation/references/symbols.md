# SB Symbols: Messstellen und Ausnahmen

Referenzstand des Drei-Master-Piloten, 300 UPM.
Alle Viererfolgen und Tabellenspalten folgen **400 / 500 / 600 / 700**.
Einheit ist die Schrifteinheit, Flächen in Schrifteinheiten².
Gerundete Abstände sind Näherungen der Kurvenmessung.
Die Werte sind Vergleichsfälle für diese Zeichnungen, kein Standard für andere Fonts oder SF Symbols.
Vor einer Änderung tatsächliche Konturen und Markierungen erneut lesen.

## Figuren, Schultern und Masken

| Messung | 400 | 500 | 600 | 700 |
| --- | ---: | ---: | ---: | ---: |
| `user`, `user-minus`, `user-plus`: Kopfradius außen | 75 | 75 | 75 | 78 |
| Innenradius | 56 | 53 | 50 | 50 |
| Strich | 19 | 22 | 25 | 28 |
| `users`: Kopfradius außen | 45 | 45 | 45 | 47 |
| Innenradius | 28 | 26 | 24 | 24 |
| Strich | 17 | 19 | 21 | 23 |
| Maske oben | 12,90 | 14,40 | 16,00 | 17,50 |
| Maske unten | 12,95 | 14,33 | 15,75 | 17,25 |
| `user-group`: mittlerer Kopfradius außen | 35 | 35 | 35 | 37 |
| Innenradius | 20,5 | 19 | 17,5 | 17,5 |
| Strich | 14,5 | 16 | 17,5 | 19,5 |
| Körper oben y außen / innen | 96 / 81,5 | 96 / 80 | 96 / 78,5 | 98 / 78,5 |
| Boden y außen / innen | 24 / 38,5 | 24 / 40 | 24 / 41,5 | 22 / 41,5 |
| Maske oben je Seite | 9,96 | 11,01 | 12,10 | 13,50 |
| Maske unten je Seite | 10,00 | 10,96 | 12,00 | 13,25 |

- Bei den Einzelpersonen wachsen die Schultern wie der Kopf, Standlinie y = −17 festhalten.
  Das Zeichen neben dem Kopf in `user-plus` besteht aus zwei eigenständigen, gleich gerichteten, überlappenden Balken von je 74 Länge um (244; 82,5).
  Einen um genau 90° drehen, Balkenbreite 19 / 22 / 25 / 28.
  Im Export müssen Kreuzung und vier Arme gefüllt sein.
  Diese ausdrücklich abgestimmte Strukturänderung galt masterübergreifend und ist keine Vorgabe für `plus`.
- `users`: 7 Konturen, 100 Punkte, Vorschub 300.
  Der lokale Abstand liegt grob bei drei Vierteln der Strichstärke; `user-group` ist dichter.
  Bei `user-group` mit 10 Konturen beidseitig messen und die mittlere Figur nicht zur Spaltkorrektur skalieren.
  Die Quellvorschübe ergeben interpoliert 300 / 299,667 / 299,333 / 299, nicht viermal 300.
- **Historisch, nicht anwenden:** Die alte `users`-Reihe mit Außendurchmesser 90 bis Bold, Innendurchmesser 44 bei Bold und Masken 15,94 / 15,77 bei 600 ist überholt.
  Heute bei Bold 94 außen und 48 innen.
  Auch die alten Eckwerte R20→R26 bei innen R3 nicht ungeprüft übernehmen.
  Im früheren Zwei-Master-`user-group` wanderte die äußere Oberkante schon bei 500 auf 96,67 und bei 600 auf 97,33.
  Der obere Spalt schrumpfte auf 9,40, unten blieb er bei 10.
  Die damalige Spaltkorrektur 12,27 / 12,17 bei 600 und die spätere einzelne `{600}`-Zwischenebene waren Versuche.
  Heutige Messwerte aus den drei vollständigen Quellen bestimmen, nicht aus alten Prozentvergleichen.

## QR-Code, Fahne, Lupe und Bearbeitungsstand

- `qr-code`: nur die vier Rahmenecken verdicken.
  Linke Außenkante x = 38 / 38 / 38 / 35, innen x = 52,2724 / 54,1362 / 56 / 56.
  Die 14 Innenkonturen bilden elf unveränderte Formen, auch die kleinsten Module.
- `flag`: Tuch 18 / 20,5 / 23 / 26, Mast 17 / 19 / 21 / 24.
  Geringe Wellenamplitude, tangentialen Anschluss und runden Mastfuß auf y = −17 bewahren.
  Bei strengem Tangententest die Wellenanschlüsse eigens prüfen, nicht automatisch glätten.
- `search`: Ring 19 in Regular und 27,5 in Bold, Griff etwa 27 bzw. 35.
  Im Ausgangsvergleich lagen die Mediane bei 400/600/700 bei 19/24,7/27,5, das obere Perzentil p90 bei 27/32,3/35.
  Ein Perzentil ersetzt keinen lokalen Schnitt.
- `dollar` zeigte 16,4/20,9/23,2 im Median bei 400/600/700.
  `dollar`, `flash`, `plus`, `search` und `sliders` hatten im Vergleich einen linear abgeleiteten 600er-Stand.
  Sie belegen keinen bewusst gezeichneten Wachstumswechsel.
  `flag`, `qr-code`, `user`, `user-group`, `user-minus`, `user-plus` und `users` besitzen dagegen eigene Zwischenzeichnungen.

## Pfeile, Pfund und Sichel

Auch diese fünf Motive haben ausgearbeitete, gespeicherte 600er- und 700er-Vordergründe.
Der frühere Befund identischer Zeichnungen in allen Quellen ist überholt.
Im bestätigten Stand blieben Bold `refresh` und `return` grün, die übrigen acht Zielzeichnungen waren pink.
Ein älterer variabler Export zeigte für diese fünf trotzdem konstante Flächen über die Achse.
Deshalb den Exportstand selbst prüfen und niemals aus einer alten Binärdatei auf fehlende Master schließen.

| Lokale Messung | 400 | 500 | 600 | 700 |
| --- | ---: | ---: | ---: | ---: |
| `refresh`: oben bei x=150 | 19 | 22 | 25 | 28 |
| Rechts bei y=110 | 18 | 21 | 24 | 27 |
| Linke Diagonale | 18,38 | 21,38 | 24,38 | 27,38 |
| Pfeilkopf zum freien Ende | 38,36 | 38,69 | 39,01 | 39,40 |
| `refresh2`: oben, linker Schaft, linke Diagonale | 19 | 22 | 25 | 28 |
| Erste Öffnung | 33,71 | 34,03 | 34,34 | 34,75 |
| Gegenöffnung | 33,43 | 33,74 | 34,05 | 34,46 |
| `return`: Schaft und Bogen | 19 | 22 | 25 | 28 |
| Diagonale | 19,01 | 22,01 | 25,01 | 28,01 |
| Oberes Ende zum Pfeilkopf | 80,90 | 77,90 | 74,90 | 71,90 |
| `pound`: Stamm bei y=140 | 21 | 24 | 27 | 30 |
| Querstrich bei x=167 | 18 | 20,5 | 23 | 26 |
| Fuß bei x=170 | 19 | 21,75 | 24,5 | 27,5 |
| Querstrich zum oberen Bogen | 64,09 | 61,94 | 59,81 | 57,36 |
| Querstrich zum Fuß | 79 | 76,38 | 73,75 | 70,75 |
| `moon`: links, unten, konkaver Bogen | 19 | 22 | 25 | 28 |
| Spitzenbögen zueinander | 96,71 | 96,71 | 96,71 | 90,71 |
| Eingeschlossene Weißfläche | 20 577 | 18 334 | 16 257 | 16 257 |

Vorschub `refresh` 298, für die vier anderen 300.
Die drei Refresh-Öffnungen dürfen nicht schrumpfen; bei `return` und `pound` sind die gemessenen Freiräume keine solchen Masken.
Sie müssen offen und lesbar bleiben.

### Konstruktionsdetails für diese Zeichnungen

- Die Hauptstriche mit Startbreite 19 erhalten pro Flanke `d = 0 / 1,5 / 3 / 4,5`.
  Bei beiden Refresh-Motiven die Kappen entlang des Strichs um `3,15·d` zusätzlich zurückziehen und den Abstand erneut messen.
  Drei konzentrische Paare bei `refresh`, zwei bei `refresh2`; Innenradius `12−d`, Glättung `1,2/(12−d)`.
  Freie Kappen nativ runden: Radius `8,25+d` mit Glättung `0,75/(8,25+d)` bzw. `7,55+d` mit `1/(7,55+d)`.
  Das sind Parameter der bearbeiteten Master, keine automatische Rundung der Instanz.
- `return`: am 45°-Anschluss die versetzten Geraden schneiden.
  Hier beträgt die Verschiebung entlang des Schafts `(1+√2)·d`; Außen-/Innenradius des Bogens in Regular 71,5 / 52,5.
- `pound`: je Seite am Balken `b = 0 / 1,25 / 2,5 / 4`, am Fuß `f = 0 / 1,375 / 2,75 / 4,25`.
  Native Radien in 600/700 für Balken `8+b`, Fuß `8+f`, differenzierte Übergänge `6+0,65·f`, jeweils ohne zusätzliche Glättung.
  Die drei Teile nicht gleich stark verschieben.
- `moon`: sämtliche 30 Außenpunkte einschließlich Griffe 400→600 fest; danach alle 30 Innenpunkte 600→700 fest.
  Innen den konvexen Radius 102,5→96,5, den konkaven Gegenradius etwa 68,55→74,55 ändern.
  Den kleinen Spitzenradius 3 erhalten.
  Bestimme den Mittelpunkt jeder tangierenden Spitze als passenden Schnitt der Kreise mit Radien `Körperradius−3` und `Gegenradius+3` um die jeweiligen Bogenzentren.
  Bei Bold den äußeren Körperradius 121,5→124,5 erhöhen und den äußeren Gegenradius um 3 reduzieren.
  Die Gegenhebelverhältnisse an den vier Übergängen fixieren: Ein erster Versuch mit glatten Mastern zeigte zwischen ihnen bis zu 0,9° Abweichung, korrigiert unter 0,01°.
