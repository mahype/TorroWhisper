# TorroWhisper — Design-Ergänzungen

Verbindliche Quelle für die ganze Torro-Familie bleibt das Design-Repo
`mahype/torro-design` (`app-design.md`, `design-guide.html`). Hier stehen nur
die Regeln, die **nur für TorroWhisper** gelten und davon abweichen oder sie
ergänzen. Bei einem Konflikt gilt für TorroWhisper diese Datei.

Festgelegt von Sven Wagener am 14.12.2026 im Rahmen der WCAG-2.1-A/AA-Umsetzung
(#10, [`docs/ACCESSIBILITY-AUDIT.md`](ACCESSIBILITY-AUDIT.md)).

---

## 1. Rot heißt in der Aufnahmeanzeige „nimmt auf“

Abweichung von `app-design.md` §Statusfarben. Dort steht Grün für „läuft, in
Ordnung“ (bisher auch für die Aufnahme) und Rot für „kaputt, abgelehnt“.

- In der Aufnahmeanzeige (kompakte Leiste und Live-Text-Blase) ist der
  Statuspunkt während der Aufnahme **rot**. Das ist Systemrot (`.red`), nicht
  Markenrot: Markenrot ist weiterhin nie eine Statusfarbe.
- Neben dem Punkt steht immer das Wort „Aufnahme“. Der Punkt erklärt sich nie
  allein (§Statuspunkt gilt weiter, inklusive Accessibility-Label).
- Die übrigen Phasen der Aufnahmeanzeige: Verarbeitung (Transkription,
  Nachbearbeitung) und fertig sind grün, Fehler sind rot und stehen immer
  ausgeschrieben da, Hinweise (Zwischenablage, Modell) sind orange.
- Bewegung: Der Punkt pulsiert weich mit höchstens 1 Hz und flackert nie. Ist
  „Bewegung reduzieren“ an, steht er still.
- Außerhalb der Aufnahmeanzeige gelten die Statusfarben der Familie
  unverändert.

## 2. Kleine Texte: `Color.primary` mit 0,6 (hell) bzw. 0,7 (dunkel) statt `.secondary`

- Hilfs-, Hinweis- und Statustexte unter 18 pt nutzen im hellen
  Erscheinungsbild `Color.primary.opacity(0.6)` und im dunklen
  `Color.primary.opacity(0.7)` statt `.secondary`. In SwiftUI etwa mit
  `@Environment(\.colorScheme)` und
  `Color.primary.opacity(colorScheme == .dark ? 0.7 : 0.6)`. Beispiele sind die
  Hinweiszeile der Aufnahmeanzeige, Unterzeilen in den Einstellungen und
  „Schlüssel gespeichert“.
  Grund: `.secondary` erreicht auf hellem Grund nur etwa 3,6–3,9 : 1 und
  verfehlt damit WCAG 1.4.3 (4,5 : 1 für Text unter 18 pt).
- `.tertiary` wird für Text nicht verwendet.
- Kleinster Text ist 11 pt (bei Größenstufe Normal).
- Bedeutung nie allein über Farbe: Bei farbigen Zuständen (Status-Chips,
  Ausnahme-Chips, „Schlüssel gespeichert“) trägt nur der Punkt oder das Symbol
  die Farbe. Der Text bleibt `.primary` bzw. `Color.primary` mit 0,6 (hell) / 0,7
  (dunkel).
  Das ersetzt für TorroWhisper die Textfarben in `app-design.md` §Chips &
  Kapseln (Ausnahme „Text orange“, Neutral „Text sekundär“).
- Liegt ein Text auf durchscheinendem Material und erreicht er dort keine
  4,5 : 1 (mit dem Accessibility Inspector prüfen), wird die Deckkraft erhöht,
  nie gesenkt.
- **Umsetzung (#118):** `Color.primary` ist auf macOS `labelColor`, also
  Schwarz bzw. Weiß mit 0,847 Deckkraft, nicht deckend.
  `Color.primary.opacity(0.6)` ergibt deshalb effektiv nur 0,51, praktisch
  `.secondary`, und erreicht auf hellem Fenstergrund nur 4,0 : 1 (berechnet).
  Im Code gilt daher der Stil `.smallText` (`SmallTextStyle.swift`):
  Fenster, Sheets und Formulare hell und dunkel `Color.primary.opacity(0.7)`;
  auf dem Material der Live-Text-Blase hell `0.85`, dunkel `0.95`, damit auch
  eine dunkle Blase vor einem hellen Fenster 4,5 : 1 erreicht. Mit „Kontrast
  erhöhen“ in den Systemeinstellungen volles `Color.primary`.
- Auf dem festen Schwarz der Aufnahmeanzeige gilt Weiß mit mindestens 0,7
  Deckkraft.

## 3. Toasts sind nicht per Tastatur erreichbar

- Toasts (Mikrofonprobleme, Mikrofonwechsel, Hinweise) erscheinen in nicht
  aktivierenden Panels und nehmen nie den Fokus. Das ist gewollt, damit Diktat
  und Eingabe in der Ziel-App nicht unterbrochen werden.
- Deshalb wird jeder Toast beim Erscheinen von VoiceOver angesagt, bei
  Problemen mit hoher Priorität.
- Jede Handlung in einem Toast (z. B. „Einstellungen öffnen“) muss auch an
  anderer Stelle per Tastatur erreichbar sein, etwa in den Einstellungen oder
  im Menüleisten-Menü.
- Toasts mit Handlung bleiben stehen, bis man sie schließt, und haben einen
  sichtbaren Schließen-Knopf. Reine Info-Toasts verschwinden nach 4 s, der
  Mikrofonwechsel-Toast nach 2,8 s.

## 4. Toasts wachsen mit der Größenstufe

- Die Größenstufen Normal (1,0×), Groß (1,5×) und Sehr groß (2,0×) gelten
  auch für Toasts. Schrift, Abstände, Knöpfe und Breite (Grundbreite 460 pt)
  wachsen mit dem Faktor.
- Ein Toast ist höchstens 70 % so breit wie der sichtbare Bildschirmbereich
  (`NSScreen.visibleFrame`). Wird es enger, bricht der Text um. Er wird nie
  gekürzt.
- Der Abstand zur Aufnahmeanzeige ergibt sich aus deren tatsächlicher Größe,
  nicht aus einem festen Versatz. Toast und Aufnahmeanzeige überlappen nie.
