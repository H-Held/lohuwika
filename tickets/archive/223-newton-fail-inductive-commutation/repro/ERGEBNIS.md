# Ergebnis: Kanalmodul und Feinpfad mit MSpice dev (2026-12-21)

Bibliothek `lichtmodul-v13` (Entwurf), MSpice dev (`lohuwika-dev-1221`), ngspice `-b` im Image `mspice-linux:1`.
Wandzeit = Lauf im Container (ohne Container-Start). Rohdaten in `roh/` (nicht committet).
Netzlisten: `cir/mspice/` (MSpice, Originale und `*_grenzen.cir`), `cir/ngspice/`.

**Kurzfassung:** MSpice dev bricht bei allen Kanal-Transienten (K1–K4) und beim 50-nF-Feinpfad-Transienten mit Solver-Fehlern ab. Verwertbar sind nur der stationäre Zustand EIN (S24, S30) und die Feinpfad-Arbeitspunkte (Senke 2). Die Verlustwerte und die Stabilitätswerte kommen nur aus ngspice.

## 1. Kanalmodul

Baustand: Gate 15 Ω + 7 Ω Treiber, Freilauf ES1D, 2 m LED-Kabel, 24 V, bzw. 30 V für den Lauf K4.

| Fall | MSpice | ngspice | Abweichung | Laufzeit MSpice / ngspice | Grenzprüfung |
|---|---|---|---|---|---|
| K1 PWM 80 kHz, 50 %, 24 V | **Abbruch** (rc 1): `Newton iteration failed … t=1.35e-05 s` | Eper 1,093 µJ/Periode, I_LED 1,120 A, Vds-Spitze 24,90 V, Vgs max 11,69 V, Vgs min −0,27 V | nicht vergleichbar | 121 s (Abbruch) / 2,2 s | nicht erreicht |
| K2 Mindestpuls 140 ns, 24 V | **Abbruch** (rc 1): `Newton iteration failed … t=1.35e-05 s` | Eper 0,118 µJ, I_LED 11,4 mA, Vds-Spitze 24,83 V, Vgs max 11,58 V, Vgs min −0,33 V | nicht vergleichbar | 119 s (Abbruch) / 2,3 s | nicht erreicht |
| K3 Abschaltung, 24 V | **Abbruch** (rc 1): `maximum step count 6000000 exceeded at t = 4.22e-10 s` | I_LED vor Abschaltung 2,377 A, E_aus 0,460 µJ, Vds-Spitze 24,91 V, I_D-Minimum −0,369 A | nicht vergleichbar | 23 s (Abbruch) / 0,34 s | nicht erreicht |
| K4 Abschaltung, 30 V | **Abbruch** (rc 1): `Newton iteration failed … t=1.91e-10 s` (auch ohne `grenzen.py`) | I_LED vor Abschaltung 4,255 A, E_aus 1,098 µJ, Vds-Spitze 30,96 V, I_D-Minimum −0,362 A | nicht vergleichbar | 19 s (Abbruch) / 0,34 s | nicht erreicht |
| K1 mit `--fast=2` | **Abbruch**, gleicher Fehler wie K1 | – | – | 119 s (Abbruch) / – | – |
| S24 stationär EIN, 24 V | I_LED 2,37375 A, Vds-Spitze 0,05064 V, Vgs 11,674 V | I_LED 2,37672 A, Vds-Spitze 0,05071 V, Vgs 11,674 V | I_LED −0,12 %, Vds −0,14 %, Vgs 0,00 % | 1,53 s / 0,25 s | bestanden |
| S30 stationär EIN, 30 V | I_LED 4,21258 A, Vds-Spitze 0,08997 V, Vgs 11,655 V | I_LED 4,25374 A, Vds-Spitze 0,09087 V, Vgs 11,655 V | I_LED −0,97 %, Vds −1,0 %, Vgs 0,00 % | 1,55 s / 0,23 s | **Exit 3**: `gr_xled_…_p_vmax` = 29,32 V > 24,6 V (FAIL) |

Hinweise zur Tabelle:
- **Abschaltung bei 4 A:** Der LED-Strom erreicht 4 A erst bei 30 V (ngspice 4,25 A). Bei 24 V liegt der Betriebsstrom bei 2,38 A. Fall (c) ist also bei 24 V ein Abschalten aus 2,4 A, nicht aus 4 A.
- **Fall (d) Überstrom-Selbsthaltung:** nicht simuliert. Die Schaltung nutzt einen LM393 mit Selbsthaltung, und die Bibliothek hat kein Komparator-Teil (B2 in `MSPICE_LUECKEN.md`).
- **Grenzprüfung K3/K4 (ngspice-Vorlage):** Der Schritt-Abbruch in MSpice verhindert eine Prüfung der Transienten. Die Grenzverletzung von 30 V zeigt sich deshalb nur im stationären Lauf S30.
- **S30 liegt außerhalb des LED-Messbereichs** (oberhalb 24,6 V, Extrapolation der Kennlinie). Die 1 % Abweichung ist deshalb nur eine Aussage über die Extrapolation.
- **Gate-Widerstand der Vorlage:** `pwm80k_d50_rg22.cir` hat `R602 = 22 Ω` (plus 7 Ω Treiber = 29 Ω). Der Baustand ist 15 Ω, deshalb wurde für alle neuen Läufe 15 Ω verwendet. Die Vorlage `off_30V_10nH.cir` hat bereits 15 Ω.
- **Vorladung:** Eine erste Fassung setzte `.ic` auf die ESR-Knoten `c103/c411/c412`. Dadurch entluden sich die Kondensatoren in unter 1 µs auf 0,3 V. Die Ergebnisse dieser Fassung wurden verworfen. Die Läufe oben nutzen `.ic` nur auf `rail` und `ledp`.
- **Bewusste Abweichung MSpice-Netzliste:** `method=trap` (MSpice-Standard) statt `gear` der Vorlage. Mit korrigierter Vorladung scheiterten beide Methoden am Start, deshalb ist die Methode nicht die Ursache des Abbruchs.

## 2. Feinpfad, Senke 2 (510 Ω), 25 °C, Arbeitspunkte

Sollwerte: DAC-Spannung `u = (10 MΩ·I·510 Ω + 3,3 V·100 kΩ)/(10,1 MΩ)` (idealer Verstärker). Fehler gegen Sollwert: `(I_ist − I_soll)/I_soll`. LED-Spannung als Maß für den Messbereich der LED (14,5 bis 24,6 V).

| Soll | DAC u | MSpice I / Fehler | ngspice I / Fehler | LED MSpice / ngspice | Exit MSpice |
|---|---|---|---|---|---|
| 4 mA | 2,0525 V | 4,0029 mA / +0,07 % | 3,9994 mA / −0,02 % | 14,82 / 14,85 V | 0 |
| 1 mA | 0,5376 V | 1,0029 mA / +0,29 % | 0,9994 mA / −0,06 % | 14,54 / 14,56 V | 0 |
| 0,3 mA | 0,1842 V | 0,3029 mA / +0,97 % | 0,2994 mA / −0,20 % | 14,27 / 14,31 V | 3 (LED < 14,5 V) |
| 0,1 mA | 0,0832 V | 0,1029 mA / +2,91 % | 0,0994 mA / −0,59 % | 14,09 / 14,09 V | 3 (LED < 14,5 V) |
| 0,03 mA | 0,0478 V | 0,0329 mA / +9,72 % | 0,0294 mA / −1,96 % | 14,03 / 13,83 V | 3 (LED < 14,5 V) |
| 0,01 mA | 0,0377 V | 0,0129 mA / +29,15 % | 0,0094 mA / −5,87 % | 14,01 / 13,58 V | 3 (LED < 14,5 V) |
| Aus | 0 V | 0,32 µA | 0,35 µA | 0,007 / 0,003 V | 3 (LED < 14,5 V) |

Lesehilfe:
- **4 mA ist nicht mit dem DAC erreichbar:** u = 2,0525 V liegt über dem Vollausschlag 2,048 V (12 Bit). Der Wert ist eine Rechnung, keine Schaltung.
- **Exit 3 bedeutet hier die eigene LED-Prüfung** (`.check m_vled min=14.5`, siehe L22), nicht eine Pin-Grenze.
- **Die Fehlervorzeichen unterscheiden sich** zwischen MSpice (positiv) und ngspice (negativ). Ursache nicht geklärt. Beide Modelle haben den Eingangsfehler des LM2902B (Vos 0,6 mV, Ib 10 nA an 100 kΩ, zusammen bis etwa 2 µA am Shunt). Dazu kommt der Sperrstrom des ES1D (MSpice: 200 MΩ linear, ngspice: 1 µA Stromquelle, L20) und fehlender FET-Leckstrom in MSpice (L19).
- **Senke 3 (NDT3055L)** fehlt in der Bibliothek (B1). ngspice hat sie mit DAC 0 V; MSpice nicht.

**OPV-Versorgung aus, DAC 2 V:** MSpice Exit 3 (LED-Prüfung), kein Pin-Grenzverstoß. Der Sinkstrom ist 0,32 µA, ngspice 0,35 µA. Der fehlende Gleichtaktbereich des OPV wird nicht erkannt (L21).

## 3. Feinpfad, Einschwingen mit 50 nF Streifenkapazität (0 auf Sollwert bei 2 ms)

| Sprung | MSpice | ngspice: Endwert / Fehler / Überschwingen / Einschwingzeit ±1 % | Laufzeit MSpice / ngspice |
|---|---|---|---|
| 0 → 0,1 mA | **Abbruch** (rc 1): `maximum step count 4000000 exceeded at t = 7.80e-05 s` | 0,0994 mA / −0,59 % / 0 % / 0,93 ms | 51 s (Abbruch) / 0,97 s |
| 0 → 1 mA | **Abbruch**, gleicher Fehler | 0,9994 mA / −0,06 % / 0 % / 0,18 ms | 50 s (Abbruch) / 0,99 s |

Die LED-Spannung läuft im Endzustand bei 14,09 V (0,1 mA) bzw. 14,56 V (1 mA) und liegt damit beim kleinen Sprung unter dem Messbereich.

## 4. Laufzeiten, Vergleich

- Im Kanal-Teil liefen nur die stationären Fälle vollständig. Dort ist ngspice 5 bis 6 mal schneller (0,25 s gegen 1,5 s). Die Transienten von MSpice brechen nach 20 bis 120 s ab, ngspice braucht 0,3 bis 2,3 s.
- Die Feinpfad-Arbeitspunkte: MSpice ~20 s, ngspice ~17 ms. **Nicht vergleichbar**: Der MSpice-Lauf enthält zusätzlich einen 20-µs-Transienten für die Grenzprüfung. Die Ursache der 20 s ist nicht untersucht.
- `--fast=2` brachte bei K1 keinen Gewinn, weil der Lauf vorher abbricht.

## 5. Bibliothek: Änderung

- **LED-Kennlinie korrigiert** (`parts/generic_led_strip_2000k.toml`): Die alte Konstante erzeugte 0,555 mA bei 0 V. Begründung und Nachprüfung in `MSPICE_LUECKEN.md`, Abschnitt L14. `library-test`: 48 bestanden, 0 fehlgeschlagen, 8 übersprungen (unverändert).
- `LIESMICH.md` enthält noch den alten Satz zur LED unterhalb 14,5 V. Diese Datei wurde nicht geändert.

## 6. MSpice-Lücken in diesem Lauf

Ausführlich in `MSPICE_LUECKEN.md` (Nachtrag 2026-12-21): L14 (behoben), L15 (Solver-Abbruch Kanal, hoch), L16 (Schrittkollaps 50 nF, mittel), L17 (keine Produkt-Messung, hoch), L18 (kein `.dc`, mittel), L19 (FET-Sperrstrom, Vermutung), L20 (Diodensperrstrom, Modellunterschied), L21 (OPV-Gleichtakt, hoch), L22 (untere LED-Grenze, hoch), B1 (NDT3055L fehlt), B2 (LM393 fehlt).

## 7. Korrektur 21.12.2026 (Hauptsitzung, nach Rückmeldung Nutzer)

**LED unter 14,5 V (Abschnitt 2 und 3): kein Befund, sondern eine Modellgrenze.**
- Die Exit-3-Meldungen kamen allein von der selbst gesetzten Prüfung `.check m_vled min=14.5`. Sie bedeuten nur: Die Streifenkennlinie ist unterhalb 14,5 V nicht vermessen, das Modell extrapoliert dort. Sie bedeuten nicht, dass die Schaltung falsch arbeitet.
- Gesichert ist nur die Beobachtung des Nutzers: **Bei 24 V über 1 MΩ, 100 kΩ und 10 kΩ glimmen die LEDs noch.** Der Streifen leitet und leuchtet also sichtbar bei Strömen unter 24 µA, 240 µA bzw. 2,4 mA (obere Schranken, I ≤ 24 V / R). Die zugehörigen Spannungen sind nicht gemessen.
- Für die Stromgenauigkeit der Senke ist die LED-Spannung zweitrangig, solange genug Spannung über der Senke bleibt (24 V − U_LED ≫ Shunt-Spannung). Die Fehlerwerte in Abschnitt 2 hängen vor allem an OPV-Offset, Eingangsstrom, Versatzteiler und Leckströmen, nicht an der LED-Kennlinie.
- Die abweichenden Vorzeichen MSpice (+) / ngspice (−) sind ungeklärt und deshalb **keine** belastbare Aussage über den Baustand.
- Folge für die Aus-Glimm-Frage: Wenn schon ≤ 24 µA sichtbar glimmt, ist die Grenze für „kein Glimmen“ unbekannt und liegt darunter. Die simulierten 0,32 bis 0,35 µA Aus-Strom sind 70-mal kleiner als die 1-MΩ-Beobachtung; ob das reicht, klärt nur eine Messung (siehe Plan, Messschritt LED).

**OPV-Fall „OPV_12V aus, DAC 2 V“ (Abschnitt 2, letzte Zeile): jetzt genau bestimmt.**
- TI SLOS066AE 6.1: Eingang −0,3 V bis 40 V gegen GND, unabhängig von VCC. 8.3.3: Eingänge dürfen VCC bis zum Maximalwert ohne Schaden überschreiten. ⇒ **kein Schaden.**
- 6.3/6.6: VCC 3 bis 36 V, Gleichtakt V− bis V+ − 1,5 V (25 °C) bzw. − 2 V (−40 bis 125 °C). ⇒ Bei VCC = 0 ist der OPV **außerhalb seines Betriebsbereichs**, Ausgang undefiniert.
- `grenzen.py` prüft das jetzt über Betriebsregeln (`parts/betrieb/generic_opamp_36v.toml`): Art `schaden` (Absolutgrenze) und Art `modell` (Datenblatt-Betriebsbereich verlassen). Test `bad_opamp_36v_unversorgt_dac2v.cir` meldet `modell_versorgung` und `modell_gleichtakt`, keine Schadensgrenze.
- Modellfehler behoben (Teil 0.1.1): Ohne Versorgung lag der Ausgang auf −1,4 V (Klemme relativ falsch); jetzt V− + 0,1 V. Eingangsruhestrom geht ohne Versorgung gegen 0.
