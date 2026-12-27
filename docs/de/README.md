# 828 Remote — MOTU 828 (2024)

**Sprachen:** [English](../../README.md) · [Français](../fr/README.md) · [Español](../es/README.md) · Deutsch

828 Remote steuert die acht Ausgänge der MOTU 828 (2024) über CueMix 5. Es gibt zwei Betriebsarten:

- **Client-Modus** (`cargo run`): eine Terminaloberfläche, die direkt mit CueMix 5 kommuniziert.
- **Server-Modus** (`cargo run -- serve`): ein lokaler REST- und WebSocket-Server, über den andere Programme, etwa die [3D-Fernbedienung](https://github.com/edikabe/motu-828-physical-remote), Befehle senden und Änderungen empfangen.

<p align="center">
  <img src="../terminal.webp" width="680" alt="828 Remote im Terminal: PHONES #2 bei −18 dB, Stereo-Pegelanzeigen aktiv, Stummschaltung aus">
</p>

## Schnellstart

Installiere Rust und öffne CueMix 5. Ersetze die Beispielnummer im Projektverzeichnis durch die Seriennummer deiner 828.

```sh
export MOTU_SERIAL=828E0000XX
cargo run
```

Starte bei geringer Lautstärke mit abgesetzten Kopfhörern. **← →** wechseln den Ausgang, **↑ ↓** ändern die Lautstärke, **M** schaltet stumm und **O** aktiviert Mono für MONITORING. **− / +** ändern nur die Obergrenze der Pegelanzeige.

## Die Rolle von 828 Remote

Für die [lokale 3D-Fernbedienung](https://github.com/edikabe/motu-828-physical-remote) starte stattdessen `cargo run -- serve`. Der Server hat keine Authentifizierung und muss auf `127.0.0.1:8280` bleiben. Unter macOS startet `mise run server:install` den Server jetzt und bei jeder Anmeldung. [Anleitung zu launchd (EN)](../en/server.md#launchd).

Für ein Stream Deck mit 15 Tasten installiere [MOTU 828 Studio](https://github.com/edikabe/motu-828-streamdeck-remote). Das Plugin verbindet sich direkt mit dem lokalen Server. [Versionshinweise (EN)](../../CHANGELOG.md).

```mermaid
flowchart LR
    ui["Lokale 3D-Fernbedienung"] <--> relay["Node.js-Relay"]
    relay <-->|WebSocket| api
    clients["Lokale API-Clients"] <-->|REST / WebSocket| api
    subgraph remote["828 Remote · Rust"]
        tui["Terminal"]
        api["serve"]
    end
    tui <--> cue["CueMix 5"]
    api <--> cue
    cue <--> motu["MOTU 828"]
```

## Offene Aufgaben

- Die Pegeldaten von MAIN OUT 1–2 und den vier LINE OUT-Paaren von 3–4 bis 9–10 dekodieren. Nur MONITORING und beide Kopfhörerausgänge liefern Messwerte. Fehlende Daten bedeuten nicht Stille.
- MONITORING und PHONES #1 wie PHONES #2 kalibrieren. MUTE für die Paare 1–2, 5–6, 7–8 und 9–10 am Gerät prüfen.

## Dokumentation

- [Bedienung und Diagnose](guide.md) · [Server und API (FR)](../fr/server.md)
- [Architektur und Zuständigkeiten der Komponenten](architecture.md)
- [Kommunikationsprotokoll mit CueMix 5](cuemix-protocol.md)
- [Hinweise zum Netzwerkprotokoll](network-protocol.md)
- [Projekt-Issues](https://github.com/edikabe/motu-828-remote-app/issues)

Ein großes Dankeschön an das Community-Projekt [CueMix-Bridge](https://github.com/RadekPilich/CueMix-Bridge). Dessen Quellcode lieferte wertvolle Informationen über das CueMix-Protokoll und das Nachrichtenformat. CueMix-Bridge ist ein inoffizielles Projekt; MOTU dokumentiert oder garantiert dieses Protokoll nicht. Technische Einzelheiten und Einschränkungen stehen in den [CueMix-5-Protokollnotizen](cuemix-protocol.md).
