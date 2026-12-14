# AGENTS.md

Regeln für KI-Agenten (und Menschen) in diesem Repository. Ergänzt
[`CLAUDE.md`](CLAUDE.md) — dort stehen die Regeln für das Schreiben von Issues,
hier die für Arbeitsablauf, Branches, Commits und Pull Requests, für das
Arbeiten mit Testinstanzen sowie für Design und Marke.

---

## Arbeitsablauf, Branches, Commits, PRs

### Arbeitsablauf

Idee → Konzept bzw. Doku → GitHub-Issue (KI-optimiert nach
[`CLAUDE.md`](CLAUDE.md)) → pro Issue ein eigener Branch (bzw. ein eigener
Agent-Thread) → Pull Request mit Review-Guide → Freigabe und Merge
**ausschließlich durch den Maintainer**.

Welche Arbeiten anstehen und wie sie priorisiert sind, steht in
[`ROADMAP.md`](ROADMAP.md); maßgeblich ist der Stand der GitHub-Issues.

### Branches

- Immer ab dem aktuellen `origin/main` abzweigen.
- Schema: `<typ>/<issue-nr>-<kurzbeschreibung>`, nur Kleinbuchstaben, Wörter mit
  Bindestrichen. Beispiele: `feature/100-sprachchats-stummschalten`,
  `fix/95-large-v3-final-pass`, `docs/107-roadmap-doku`. Ohne Issue (nur bei
  Kleinigkeiten): `chore/<kurzbeschreibung>`.
- Typen: `feature`, `fix`, `docs`, `chore`, `refactor`, `test`.

### Commits

- [Conventional Commits](https://www.conventionalcommits.org/):
  `<type>(<scope>): <beschreibung>`.
- Typen: `feat`, `fix`, `docs`, `chore`, `refactor`, `test`, `build`, `ci`.
- Scope ist der betroffene Bereich, z. B. `cloud`, `models`, `recording`, `ui`,
  `ci`, `deps`. Beispiele aus der Historie: `feat(cloud): …`,
  `chore(models): …`, `feat(recording): …`, `fix(ci): …`.

### Pull Requests

- Titel im Conventional-Commit-Format.
- Beschreibung enthält:
  - `Closes #<nr>` (erledigt das Issue) bzw. `Refs #<nr>` (Teilschritt),
  - eine kurze Zusammenfassung der Änderung,
  - einen **Review-Guide**: was in welcher Reihenfolge prüfen, wie manuell
    testen, welche Risiken es gibt,
  - den Test- und CI-Status.
- Nutzersichtbare Änderungen bekommen einen Eintrag im
  [`CHANGELOG.md`](CHANGELOG.md) unter `[Unreleased]`.

### Was Agenten nicht dürfen

Ohne ausdrückliche Freigabe des Maintainers gilt für KI-Agenten:

- nie direkt auf `main` pushen,
- nie selbst mergen,
- keine PRs approven,
- keine Issues schließen,
- keine Releases oder Tags erstellen,
- keine Kommentare an Dritte (externe Beitragende) schreiben.

### Öffentliches Repo

`mahype/TorroWhisper` ist öffentlich. Deshalb gehören **keine internen Infos**
in Code, Doku, Commits, Issues oder PR-Texte: keine lokalen Pfade von
Entwicklerrechnern, keine Rechner- oder Bot-Namen, keine Kunden- oder
Kontodaten, keine Secrets. Verweise auf das private Design-Repo
`mahype/torro-design` sind erlaubt (siehe unten).

---

## Testinstanzen der App starten

Beim Entwickeln wird die App oft über `./scripts/dev.sh` als **Testinstanz**
(SPM-Binary aus `.build/…/debug/`) gestartet, parallel zur beim Nutzer
**installierten** `/Applications/TorroWhisper.app`. Das ist heikel, weil beide
dieselbe Settings-Datei, denselben globalen Hotkey **und denselben
Autostart-Eintrag** teilen. Deshalb gelten folgende Regeln verbindlich:

**1. Vor dem Start einer Testinstanz immer ALLE anderen Instanzen beenden.**
Das betrifft sowohl frühere Dev-Instanzen als auch die installierte App:

```bash
pkill -f "\.build/.*/debug/TorroWhisper"                 # alte Dev-Instanzen
pkill -f "/Applications/TorroWhisper.app/Contents/MacOS"  # installierte App
```

Zwei laufende Instanzen bedeuten zwei Menüleisten-Symbole und Konkurrenz um
Hotkey und Settings — nie gleichzeitig laufen lassen.

**2. Verhindern, dass die Testinstanz nach einem Neustart automatisch von
macOS gestartet wird.** Die App registriert Autostart über einen LaunchAgent
in `~/Library/LaunchAgents/TorroWhisper.plist` (Rust-Crate `auto-launch`,
`crates/torrowhisper-bridge/src/autostart.rs`) — das gilt für die installierte
App genauso wie für die Testinstanz; einen getrennten Mechanismus (etwa
`SMAppService`) gibt es nicht (siehe
[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md#autostart)). Der Eintrag wird mit
`env::current_exe()` gebaut. Ist in den (geteilten) Settings „Bei Anmeldung
starten" aktiv, schreibt **jede gestartete Instanz beim Start die plist auf
ihren eigenen Pfad um** — die Testinstanz kapert damit den Autostart und zeigt
auf die `.build/debug`-Binary, die nach dem nächsten `swift build`-Clean evtl.
gar nicht mehr existiert.

Nach dem Start der Testinstanz deshalb **die plist prüfen und, falls sie auf
`.build/…` zeigt, zurück auf die installierte App schreiben:**

```bash
PLIST=~/Library/LaunchAgents/TorroWhisper.plist
grep -q "\.build/" "$PLIST" && sed -i '' \
  "s#<string>[^<]*\.build/[^<]*</string>#<string>/Applications/TorroWhisper.app/Contents/MacOS/TorroWhisper</string>#" \
  "$PLIST"
```

(Solange die Testinstanz die Settings nicht neu speichert, bleibt der Eintrag
korrekt — bei einer Settings-Änderung ggf. erneut prüfen.)

**3. Am Ende immer den Nutzer fragen, bevor aufgeräumt wird.** Wenn die Arbeit
mit der Testinstanz erledigt ist, **nicht eigenmächtig** beenden, sondern
fragen: *„Soll ich die Testinstanz beenden und die lokale/installierte App
wieder starten?"* Bei Ja: Dev-Instanz beenden und die installierte App starten
— deren Start registriert den LaunchAgent ohnehin wieder auf den korrekten
`/Applications`-Pfad.

```bash
pkill -f "\.build/.*/debug/TorroWhisper"
open -a /Applications/TorroWhisper.app
```

---

## Design & Marke — Torro

Verbindliche Quelle für alles, was mit der Marke Torro zu tun hat, ist das
Repository **[`mahype/torro-design`](https://github.com/mahype/torro-design)**
(privat). Es enthält Logo, Hörner-Signet, Kampfbulle, Farben, Typografie und
einen interaktiven Design-Guide (`design-guide.html`).

**Bei jeder Design-Änderung gilt: erst dort nachsehen, dann umsetzen.** Farben,
Logo-Varianten oder Schnitte nicht raten und nicht aus dem Bestand der App
ableiten — die App ist nicht die Quelle, `torro-design` ist es.

TorroWhisper-eigene Abweichungen und Ergänzungen zum Familien-Guide (u. a. aus
der Barrierefreiheits-Umsetzung #10: Rot für die Aufnahme, Textfarbe kleiner
Texte, Toasts) stehen in [`docs/DESIGN.md`](docs/DESIGN.md). Bei einem Konflikt
gilt für TorroWhisper diese Datei.

### ⚠️ Lizenz-Grenze: dieses Repo ist öffentlich

`mahype/torro-design` ist **privat**, `mahype/TorroWhisper` ist **öffentlich**.
Daraus folgt eine harte Regel:

- **Keine Schriftdateien einchecken.** *Frutiger LT* und *Minion Pro* sind
  kommerziell lizenziert (Linotype/Monotype bzw. Adobe) und nicht zur Weitergabe
  bestimmt. Sie hier zu committen wäre eine Lizenzverletzung.
- **Aber: die Wortmarke läuft trotzdem in Frutiger.** Der Design-Guide setzt sie
  in *Frutiger LT 95 UltraBlack*, und ohne den Schnitt sieht TorroWhisper nicht
  aus wie die Familie. Deshalb wird die TTF wie bei TorroMail als
  Bundle-Ressource ausgeliefert — sie liegt unter
  `apps/torrowhisper-macos/Sources/TorroWhisper/Resources/FrutigerLT-UltraBlack.ttf`
  und ist dort **per `.gitignore` ausgeschlossen**. Nicht ins Repo, wohl aber ins
  `.app`. Beschafft wird sie aus dem privaten Design-Repo:

  ```bash
  gh repo clone mahype/torro-design /tmp/torro-design -- --depth 1
  cp /tmp/torro-design/fonts/frutiger/LTe50335.ttf \
     apps/torrowhisper-macos/Sources/TorroWhisper/Resources/FrutigerLT-UltraBlack.ttf
  ```

  `scripts/build-macos-app.sh` und `scripts/dev.sh` kopieren sie von dort ins
  Bundle bzw. neben die Dev-Binary. Im Release-Workflow kommt sie aus dem Secret
  `FRUTIGER_TTF_B64` (siehe [`docs/RELEASING.md`](docs/RELEASING.md)); `TorroBrandUI.swift` registriert sie
  **prozess-lokal** (`CTFontManagerRegisterFontsForURL(…, .process, …)`), sie
  landet also nie in der Schriftsammlung des Nutzers. **Fehlt die Datei, baut und
  läuft die App trotzdem** — die Wortmarke fällt dann auf den schwersten
  Systemschnitt zurück. Ein öffentlicher Clone darf daran nie scheitern.
- **UI-Text bleibt System-Font** (SF Pro / `.system`). Frutiger ist ausschließlich
  Wortmarken-Schnitt (Hero, Sidebar-Fuß), nie UI-Fließtext.
- **Grafik-Assets** (Logo, Hörner, Bulle) sind Eigenassets aus „Torro Forms" und
  dürfen übernommen werden. Übernommene Vektoren liegen unter
  [`apps/torrowhisper-macos/Resources/Brand/`](apps/torrowhisper-macos/Resources/Brand/).
- Das Bull-Motiv basiert auf einer lizenzierten iStock-Illustration — nicht in
  neue Kontexte weiterlizenzieren.

### Farben

Maschinenlesbar in `tokens/tokens.json` des Design-Repos, in Swift gespiegelt in
[`TorroBrand.swift`](apps/torrowhisper-macos/Sources/TorroWhisper/TorroBrand.swift).

| Rolle | HEX | Swift | Einsatz |
|---|---|---|---|
| **Torro Rot** | `#D50C0C` | `Color.torroRed` / `.torroAccent` | Kernfarbe, Akzent, Grundflächen |
| Rot (dunkel) | `#A50A0A` | `Color.torroRedDeep` | Verläufe, Hover, Tiefe |
| Schwarz | `#0E0E0F` | `Color.torroBlack` | Kontur (Bulle), Text |
| Silber | `#C4C3C3` | `Color.torroSilver` | Wortmarken-Zusatz |
| Weiß | `#FFFFFF` | `.white` | Schrift auf Rot |

- **`#D50C0C` ist verbindlich.** Nicht verschieben, nicht entsättigen, nicht
  „für Dark Mode anpassen". Der Rotton ist in beiden Appearances derselbe.
- In der App **nicht `Color.accentColor`** verwenden — das ist der
  System-Akzent (blau) und nicht die Marke. Immer `Color.torroAccent`.
- `Color.red` (System-Rot) bleibt für Status/Fehler-Semantik reserviert und ist
  bewusst *nicht* das Marken-Rot — die beiden nicht vermischen.

### Typografie

- Hausschrift der Marke ist **Frutiger LT**, Logo-Schnitt **95 UltraBlack**.
- Der Schnitt wird **als Bundle-Ressource ausgeliefert, aber nicht committet**
  (siehe Lizenz-Grenze) und trägt allein die **Wortmarke**. UI-Text nutzt die
  System-Schrift.
- Sekundärschrift der Marke: Minion Pro (Print/Fließtext) — für diese App
  irrelevant.

### Logo-Einsatz

| Element | Datei | Hinweis |
|---|---|---|
| App-Icon | `Resources/Brand/torrowhisper-icon.svg` | Produkt-Icon: Hörner oben, Pegel-Glyph darunter, weiß auf rotem Verlauf (Design-Guide 07/08) |
| Hörner-Signet | `Resources/Brand/horns-{white,red,black}.svg` | kleine Akzente, Loader, Wasserzeichen |
| Grund-Quadrat | `Resources/Brand/torro-logo-square.svg` | nur Hörner auf Rot — Familien-Grundform, **nicht** das App-Icon |
| Wortmarke | nur im Design-Repo | „TORROFORMS" — gehört zur Forms-Marke, **nicht** in diese App |

**So:**
- Das volle Rot als Grund nutzen — die Marke ist für Rot gebaut.
- Auf hellem Grund die rote Fassung von Signet/Wortmarke einsetzen.
- Für kleine Größen das **Hörner-Signet** statt einer gestauchten Wortmarke.
- Freiraum: mindestens eine Hornhöhe rundherum.
- Vektoren verwenden (Outlines), keine gerasterten Logos.

**Nicht:**
- Rotton verschieben oder entsättigen.
- Logo verzerren, neigen oder die Schnittstärke wechseln.
- Weißes Signet auf hellen Grund setzen (unlesbar).
- Schlagschatten oder Effekte auf das flache Logo legen.

### Umsetzung in dieser App

- **Signet:** [`TorroHorns`](apps/torrowhisper-macos/Sources/TorroWhisper/TorroBrand.swift)
  ist eine SwiftUI-`Shape`, aus `horns-white.svg` konvertiert. Als Shape statt
  Bild, damit sie über `foregroundStyle` einfärbbar ist (die Varianten
  weiß/rot/schwarz sind dieselbe Geometrie) und ohne Resource-Plumbing durch das
  `.app`-Bundle auskommt. Natürliches Seitenverhältnis ≈ 1.73:1 → mit
  `.aspectRatio(contentMode: .fit)` layouten.
- **Pegel-Glyph:** [`TorroWaveform`](apps/torrowhisper-macos/Sources/TorroWhisper/TorroBrand.swift)
  ist der Funktions-Glyph der App (fünf gerundete Balken), als Shape aus dem
  24×24-Glyph in `torrowhisper-icon.svg` konvertiert — analog zum Signet
  einfärbbar und ohne Resource-Plumbing.
- **Logo-Kachel:** `TorroLogoTile` — Hörner-Signet über dem Pegel-Glyph auf rotem
  Verlaufs-Squircle, für Stellen an denen sich die App selbst repräsentiert
  (Onboarding, „Über"). Beide Elemente werden mit den Maßverhältnissen aus
  `torrowhisper-icon.svg` platziert (120-Einheiten-Icon), damit die Kachel das
  App-Icon in klein *ist* und kein Nachbau.
- **App-Icon:** wird von [`scripts/generate-app-icon.swift`](scripts/generate-app-icon.swift)
  aus `torrowhisper-icon.svg` erzeugt (`swift scripts/generate-app-icon.swift`
  im Repo-Root). Das Skript rendert den Vektor unverändert und legt nur die
  macOS-Squircle-Maske darüber. Icon-Änderungen gehen über das Skript, nicht
  über manuell bearbeitete `.icns`.
- **Menüleisten-Symbol:** bleibt das SF-Symbol `megaphone` / `megaphone.fill`
  als Template-Image (`AppDelegate.statusImage`). **Nicht durch das Logo
  ersetzen.** macOS erwartet in der Menüleiste einachsige Template-Symbole, die
  sich der Appearance und Tint anpassen; ein rotes Logo bräche dort aus und wäre
  bei 16 pt zudem unleserlich. Das ist eine bewusste Entscheidung — nicht
  „korrigieren".

### Assets aktualisieren

Ändert sich etwas im Design-Repo:

```bash
gh repo clone mahype/torro-design /tmp/torro-design -- --depth 1
cp /tmp/torro-design/logo/horns/horns-*.svg \
   /tmp/torro-design/logo/icon-square/torro-logo-square.svg \
   /tmp/torro-design/logo/icon-square/products/torrowhisper-icon.svg \
   apps/torrowhisper-macos/Resources/Brand/
swift scripts/generate-app-icon.swift
```

Danach `TorroBrand.swift` gegen `tokens/tokens.json` abgleichen; wenn sich die
Hörner-Geometrie geändert hat, `TorroHorns` neu aus dem SVG konvertieren.
**Fonts nur als git-ignorierte Bundle-Ressource** (siehe Lizenz-Grenze) — nie
committen.

### Design-Entscheidungen gehören in den Guide

Stellt sich beim Umsetzen heraus, dass eine Guide-Vorgabe hier nicht passt, wird
**nicht hier eine Ausnahme notiert**, sondern die Regel in `app-design.md` im
Repo [`mahype/torro-design`](https://github.com/mahype/torro-design) präzisiert —
sonst driften die Apps der Familie auseinander und jede sammelt ihre eigenen
Sonderfälle. Der Guide ist die Quelle, diese Datei verweist nur darauf.

Auf diesem Weg bereits im Guide geschärft (dort nachlesen, nicht hier):

- **Wizard / Sheet** — der feste Rahmen und „Abbrechen" gelten für Sheets, die
  *committen*; Flächen, die direkt ins Model schreiben, tragen nur „Fertig" und
  werden nach Inhalt bemessen.
- **Schritt-Zeile (Onboarding)** — als Navigations-Rail bleibt der Titel
  `subheadline`.
- **Übernehmen in eine neue App** — `swift/TorroBrandUI.swift` im Design-Repo ist
  älter als die Prosa (Hero noch als Karte); bei Konflikt gilt der Text.
  Bausteine ohne Aufrufer sind Absicht.
