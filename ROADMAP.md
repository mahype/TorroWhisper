# TorroWhisper — Roadmap

Diese Datei ordnet die geplanten und laufenden Arbeiten an TorroWhisper ein.
**Status-Quelle sind die GitHub-Issues und Pull Requests** — diese Datei sortiert
sie nur nach Priorität und gibt Kontext. Was bereits ausgeliefert ist, steht
ausführlich im [CHANGELOG](CHANGELOG.md).

Stand: v0.12.2 (09.11.2026) und `main` vom 14.12.2026 (inkl. PR #103, #104, #110).

---

## Erledigt bis v0.12.2

Kurzüberblick; Details im [CHANGELOG](CHANGELOG.md). Die Version nennt das
erste Release, das die Änderung enthält.

- **Stabilität & Logging** — Datei-Logging, Panic-Hook und strukturierte
  Diktat-Fehler (v0.4.0), Fehlerzustand und Logzugriff in der Hilfe, grüne
  „Fertig"-Bubble (v0.5.0) —
  [#11](https://github.com/mahype/TorroWhisper/issues/11),
  [#12](https://github.com/mahype/TorroWhisper/issues/12),
  [PR #18](https://github.com/mahype/TorroWhisper/pull/18)
- **Zentrales LLM-Modell-Management & Provider** — Provider-Schicht, Registry,
  Cloud-LLMs mit API-Keys in der Keychain, Wiederverwendung vorhandener
  Ollama-/LM-Studio-Modelle (v0.5.0) —
  [#14](https://github.com/mahype/TorroWhisper/issues/14),
  [#6](https://github.com/mahype/TorroWhisper/issues/6)
- **Nachbearbeitungs-Pipeline** — geordnete, pro Modus konfigurierbare Stages
  (v0.5.0) — [#16](https://github.com/mahype/TorroWhisper/issues/16)
- **Plugin-System, Phase 1 (intern)** — Plugin-API mit stabilem Vertrag, siehe
  [docs/PLUGIN_API.md](docs/PLUGIN_API.md) (v0.5.0) —
  [#15](https://github.com/mahype/TorroWhisper/issues/15)
- **Wörterbuch / Wort-Ersetzungen** — globale Liste `Muster → Ersetzung` (v0.3.0),
  seit der Pipeline eine eigene Stage; **Auto-Korrektur** als Pipeline-Stage
  (Modi „Aus" und „LLM"; v0.5.0) —
  [#16](https://github.com/mahype/TorroWhisper/issues/16)
- **Chat-Plugin (KI-Voice-Chat mit TTS)** — umgesetzt und in v0.5.0 wieder
  entfernt, Fokus auf Diktat —
  [#17](https://github.com/mahype/TorroWhisper/issues/17),
  [#34](https://github.com/mahype/TorroWhisper/issues/34)
- **Live-Transkription während der Aufnahme** (nur Whisper; v0.6.0) —
  [#41](https://github.com/mahype/TorroWhisper/issues/41)
- **Parakeet Ultra als Standard und Modell-Stufen** (Empfohlen / Stabil /
  Experimentell / Veraltet; v0.11.0) —
  [#61](https://github.com/mahype/TorroWhisper/issues/61),
  [#67](https://github.com/mahype/TorroWhisper/issues/67)
- **Gemma-4-QAT-Modelle für die Nachbearbeitung** (E2B, E4B, 12B; v0.11.0) —
  [#62](https://github.com/mahype/TorroWhisper/issues/62)
- **Cloud-Transkription mit OpenAI** (GPT-4o Transcribe, GPT-4o mini
  Transcribe, Whisper über die OpenAI-API; v0.12.0) —
  [#80](https://github.com/mahype/TorroWhisper/issues/80)

### Seit v0.12.2 auf `main` (noch nicht released)

- **Weitere Cloud-Transkriptionsmodelle** — OpenAI *GPT Transcribe* und Mistral
  *Voxtral Small Transcribe 3*; die GPT-4o-Modelle und *Whisper (OpenAI API)*
  werden von OpenAI am 26.02.2027 abgeschaltet. Enthält zusätzlich einen CI-Fix
  (RustSec-Lockfile, FluidAudio-Schritt) —
  [PR #103](https://github.com/mahype/TorroWhisper/pull/103)
- **Parakeet TDT v3 entfernt, Whisper-Kurznamen korrigiert** — v3 wird nicht
  mehr angeboten; Installationen mit v3 wechseln auf Parakeet Ultra, die alten
  Dateien lassen sich über einen einmaligen Hinweis löschen —
  [PR #104](https://github.com/mahype/TorroWhisper/pull/104)
- **Abhängigkeiten aktualisiert, LLM-Helper an llama-cpp-2 0.1.161 angepasst**
  (neue Vokabular-API für Tokenisierung) —
  [PR #110](https://github.com/mahype/TorroWhisper/pull/110)

---

## In Arbeit

Offene Pull Requests bzw. Issues, an denen gerade gearbeitet wird. **Nicht
erledigt**, bis sie gemergt und released sind.

- **Andere Sprachchats beim Diktieren stummschalten** — neue Einstellung; ersetzt
  den Ansatz aus [#100](https://github.com/mahype/TorroWhisper/issues/100) /
  [PR #101](https://github.com/mahype/TorroWhisper/pull/101) (frei
  konfigurierbare Shell-Befehle bei Aufnahmebeginn und -ende) —
  [#106](https://github.com/mahype/TorroWhisper/issues/106)

---

## Als Nächstes

- **Rust-Desktopoberfläche mit Toolwerk UI, Vorbereitung Windows/Linux** —
  Status: Planung; wartet auf die Desktop-Definition von Toolwerk UI —
  [#99](https://github.com/mahype/TorroWhisper/issues/99)
- **Einheitliche Modellverwaltung** — Rollen Transkription und Nachbearbeitung
  als zentrale Quelle der Wahrheit. Die im Issue vorgesehene Rolle
  „Sprachausgabe" hat derzeit keinen Verwender, weil TTS mit v0.5.0 entfernt
  wurde — [#28](https://github.com/mahype/TorroWhisper/issues/28)
- **Persönliches Sprachgedächtnis** — Wörterbuch (v1) und Historie existieren;
  offen sind Lernregeln, Kontextprofile und ein Vokabular-Prompt bzw. Keywords
  für Whisper und Cloud-Modelle —
  [#42](https://github.com/mahype/TorroWhisper/issues/42)
- **Accessibility / WCAG 2.1 A/AA** — Audit vom 10.06.2026 in
  [docs/ACCESSIBILITY-AUDIT.md](docs/ACCESSIBILITY-AUDIT.md); vor der Umsetzung
  gegen den aktuellen Code prüfen. Querschnittsthema, blockiert nichts —
  [#10](https://github.com/mahype/TorroWhisper/issues/10)

---

## Später / Experimentell

Kandidaten für die Stufe „Experimentell" im Sinne von
[#67](https://github.com/mahype/TorroWhisper/issues/67).

- **Qwen3.5-4B und Ministral 3B als Nachbearbeitungsmodelle** — Voraussetzung:
  Der LLM-Helper liest das Chat-Template aus der GGUF-Datei (heute fest auf das
  Gemma-Format eingestellt) —
  [#68](https://github.com/mahype/TorroWhisper/issues/68)
- **Canary-1B-v2** — Transkription über FluidAudio, eigene Anbindung im Fork —
  [#69](https://github.com/mahype/TorroWhisper/issues/69)
- **Nemotron Streaming Multilingual** — Live-Transkription auf der Neural
  Engine — [#70](https://github.com/mahype/TorroWhisper/issues/70)
- **Cohere Transcribe** — zuerst Lizenz und Sprachen klären —
  [#71](https://github.com/mahype/TorroWhisper/issues/71)
- **Final-Pass: Large v3 bei langen Takes unter WER 0,05** —
  [#95](https://github.com/mahype/TorroWhisper/issues/95)

---

## Ideen ohne eigenes Issue

- **Adaptives Lernen aus Nachkorrekturen** — Die Idee, Korrekturen direkt nach
  dem Einfügen zu erkennen und als Wörterbuch-Einträge vorzuschlagen, ist in das
  persönliche Sprachgedächtnis aufgegangen. Weiterverfolgt wird sie dort:
  [#42](https://github.com/mahype/TorroWhisper/issues/42).
- **Chat-/Voice-Assistant-Modus** — Der KI-Voice-Chat wurde umgesetzt
  ([#17](https://github.com/mahype/TorroWhisper/issues/17)) und in v0.5.0 zugunsten
  des Diktats wieder entfernt
  ([#34](https://github.com/mahype/TorroWhisper/issues/34)). Eine Reaktivierung
  läuft nur über ein neues Issue; der alte Stand liegt im Branch
  `feat/chat-plugin` (siehe [docs/PLUGIN_API.md](docs/PLUGIN_API.md)).

### Reihenfolge der Verarbeitung

Zur Einordnung neuer Ideen: Ein Diktat läuft heute so durch die App —
Transkription → Wörterbuch → Auto-Korrektur → LLM-Nachbearbeitung → Einfügen in
die aktive App. Die drei mittleren Schritte sind Stages der
Nachbearbeitungs-Pipeline ([#16](https://github.com/mahype/TorroWhisper/issues/16))
und lassen sich pro Modus ein- und ausschalten.
