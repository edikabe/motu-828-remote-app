# 828-remote — Netzwerk-Fernbedienung für MOTU 828

**Sprachen:** [English](../../README.md) · [Français](../fr/README.md) · [Español](../es/README.md) · Deutsch

<p align="center">
  <img src="https://cdn-data.motu.com/django_prod/filer_public/47/c7/47c7aa30-d21f-4d4f-954f-8c663ecf3644/828-hero-on-black-bkgnd2.jpg" width="800" alt="MOTU-828-Audiointerface">
</p>
<p align="center"><sub>Offizielles Produktbild: <a href="https://motu.com/en-us/products/828/">MOTU-828-Produktseite</a></sub></p>

## Überblick

Dieses Projekt soll eine Fernbedienung für die aktuelle MOTU 828 (Modell 2024, nicht das ältere Modell) entwickeln. Langfristig soll das Audiointerface über ein Netzwerk gesteuert werden können.

<p align="center">
  <img src="../terminal.webp" width="680" alt="828 Remote im Terminal: PHONES #2 bei −18 dB, Stereo-Pegelanzeigen aktiv, Stummschaltung aus">
</p>

## Die Rolle von 828 Remote

Mit `828-remote` steuerst du die 828 im Terminal. Mit `828-remote serve` kann die [lokale 3D-Fernbedienung](https://github.com/edikabe/motu-828-physical-remote) Befehle senden und Änderungen empfangen. Beide Modi kommunizieren mit CueMix 5. Der Server lauscht nur auf `127.0.0.1:8280`.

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

## Danksagung

Ein großes Dankeschön an das Community-Projekt [CueMix-Bridge](https://github.com/RadekPilich/CueMix-Bridge). Dessen Quellcode lieferte wertvolle Informationen über das CueMix-Protokoll und das Nachrichtenformat. CueMix-Bridge ist ein inoffizielles Projekt; MOTU dokumentiert oder garantiert dieses Protokoll nicht. Technische Einzelheiten und Einschränkungen stehen in den [CueMix-5-Protokollnotizen](cuemix-protocol.md).

## Erster Schritt: lokaler Rust-Prototyp

Das Programm **828-remote** verbindet sich mit dem WebSocket von CueMix 5. Das Cargo-Paket heißt `remote-828`, da Rust keine Paketnamen erlaubt, die mit einer Ziffer beginnen. Ohne Befehl öffnet es ein kompaktes, zentriertes Ratatui-Karussell für MONITORING, PHONES #1, PHONES #2 und die LINE OUT-Paare 3-4, 5-6, 7-8 und 9-10 (Lautstärke, bei 3-4 auch Stummschaltung) mit einer LCD-Anzeige und einer cyanfarbenen Teilkreisanzeige in dB, inspiriert vom Ausgangsdial des 828-Frontdisplays. Der Bogen zeigt die Lautstärkeeinstellung; ein zentriertes vertikales Stereo-VU-Meter ersetzt die ungenutzten Eingang/Ausgang-Tabs und zeigt Live-Pegel auf einer vorläufigen nichtlinearen dB-Skala (−∞, −48, −24, −12, 0), mit bewusst mehr Anzeigeraum für höhere Pegel; der Status hängt vom ausgewählten Ausgang ab. ←/→ wählt den Ausgang; ↑/↓ regelt dessen Lautstärke, `m` schaltet Mute des ausgewählten Ausgangs um, wenn sein Zustand bekannt ist, und `o` schaltet MONITORING zwischen Mono und Stereo. Beim Halten wiederholt ↑/↓ alle 250 ms, sobald das Terminal Tastenwiederholung meldet, und beschleunigt nach 1/3/5 Sekunden auf 2/3/5 dB; Umschalt+↑/↓ ändert den Pegel um 3 dB. Mit `q` oder Esc wird das Programm beendet. Die Anwendung merkt sich die zuletzt ausgewählte Anzeige und stellt sie beim nächsten Start wieder her; beim ersten Start wird MONITORING ausgewählt. Wenn CueMix den Anfangszustand eines Ausgangs noch nicht gemeldet hat, zeigt die Oberfläche `— dB` oder `?`; Lautstärkeänderungen und Mute-Umschaltungen warten auf einen bekannten Zustand, während `mute`/`unmute` ausdrücklich erzwungene Befehle bleiben.

Mit `t` öffnet sich die Farbauswahl. ↑/↓ zeigt MOTU Midnight, Dracula, Nord, Gruvbox Dark und Tokyo Night in der gesamten Oberfläche als Vorschau; Enter speichert die Auswahl (`theme = "nord"`) in `~/.config/remote-828.toml`, Esc bricht ab.

Der Benutzer hat die Zuordnung `dB = -trim` für MONITOR empirisch bestätigt. Der Benutzer hat die HP1-Trim-IDs `1388000f`/`1388000b` und HP2-IDs `1388000d`/`13880009` sowie das Schreiben beider Parameter für jeden Ausgang bestätigt. Die dB-Zuordnung für Kopfhörer bleibt vorläufig.

```sh
mise install
mise run build
mise run control --
mise run control -- interactive
mise run control -- trace
mise run control -- trace --events
```

## Live-Protokoll-Trace

Führe `mise run control -- trace` aus, um eine passive WebSocket-Verbindung herzustellen. Der Trace schreibt keine CueMix-Parameter und schaltet sich nicht zwischen CueMix und dessen Dienst. Standardmäßig gibt er alle empfangenen Binärframes hexadezimal aus; `--raw` wählt diese Ansicht explizit. Für eine übersichtlichere Live-Ansicht dient `mise run control -- trace --events`: Sie zeigt Kandidaten für Parameterereignisse mit fünf Byte (`4-Byte-ID + 1-Byte-Wert`), benennt bekannte IDs und zeigt unbekannte IDs ebenfalls an. Frames anderer Längen werden in dieser Ansicht ausgeblendet. Das ist eine Heuristik auf Grundlage der beobachteten Frames, keine offizielle MOTU-Spezifikation; im Rohmodus lässt sich alles untersuchen.

Auf dieser 828 erzeugten zwei Klicks auf Mute für Headphones #1 diese fünf Byte langen Zustandsereignisse:

```text
04 04 00 0a 01
04 04 00 0a 00
```

Der Benutzer hat beim Umschalten von Mute für Headphones #2 außerdem diese Ereignisse erfasst:

```text
04 04 00 0c 01
04 04 00 0c 00
```

Damit sind die HP1-Mute-ID `0404000a` und die auf diesem Gerät beobachteten Zustandswerte bestätigt. Das Programm verfolgt den Zustand und kann Schreibvorgänge senden; deren Hardwarewirkung muss noch getestet werden. Der Benutzer hat auch die HP2-Mute-ID `0404000c` mit den Werten `01` und danach `00` erfasst. Das stimmt mit der CueMix-Bridge-Zuordnung `HP2 MUTE` überein; die Anwendung verfolgt auch diesen Zustand. Zum Beispiel bezeichnet die gefilterte Ansicht `0404000a` als `PHONES #1 MUTE` und zeigt den Rohwert an; unbekannte Fünf-Byte-IDs bleiben zur Protokollentdeckung sichtbar:

```text
RX EVENT PHONES #1 MUTE [0404000a] = 0x01
RX EVENT PHONES #2 MUTE [0404000c] = 0x01
```

Der Benutzer hat die Headphones-#1-Trim-IDs `1388000f`/`1388000b` und Headphones-#2-IDs `1388000d`/`13880009` sowie das Schreiben beider Parameter für jeden Ausgang bestätigt. Laut Benutzer hat HP1 keine Mono-Steuerung; eine HP2-Mono-Zuordnung ist derzeit nicht bekannt. Die Wirkung von HP2-Mute-Schreibvorgängen aus der Anwendung muss noch an der Hardware getestet werden. Der Benutzer hat die MONITOR-MONO-ID `139a0000` bestätigt, aber ihre Hardwarewirkung/Polarität und die MONITOR-Mute-ID `139b0000` sind noch nicht verifiziert. Die Einzelbefehle `mute`/`unmute` und `toggle-mono` gelten weiterhin für MONITOR; `up` und `down` sind ebenfalls verfügbar.

Die Beispiel-Seriennummer `828E0000XX` ist fiktiv; ersetze sie mit `--serial` oder `MOTU_SERIAL` durch deine eigene. Standardmäßig verwendet die Anwendung `127.0.0.1:1281`:

```sh
mise run control -- --host 192.168.1.20 --port 1281 --serial 828E0000XX interactive
mise run control -- --host 127.0.0.1 --port 1281 --serial 828E0000XX up
mise run control -- mute
mise run control -- unmute
mise run control -- toggle-mono
```

Die Verbindung kann auch über Umgebungsvariablen konfiguriert werden:

```sh
export MOTU_HOST=127.0.0.1
export MOTU_PORT=1281
export MOTU_SERIAL=828E0000XX
mise run control -- up
```

Die fiktive Seriennummer durch die eigene ersetzen. `MOTU_HOST`, `MOTU_PORT` und `MOTU_SERIAL` werden verwendet, sofern sie nicht durch die jeweilige CLI-Option überschrieben werden. Alternativ überschreibt `MOTU_WS_URL='ws://127.0.0.1:1281/828E0000XX'` die vollständige URL (einschließlich der CLI-Verbindungsoptionen). Hilfe gibt es mit `mise run control -- --help`.

Die MONITOR-Steuerung und die Befehle `up` / `down` wurden vom Benutzer auf seiner 828 als funktionsfähig bestätigt. Andere CueMix-Parameter wurden noch nicht überprüft. Weitere Informationen enthalten die [CueMix-5-Protokollnotizen](cuemix-protocol.md).

## Langfristiges Ziel

Eine physische Fernbedienung mit Komponenten wie diesen bauen:

- ESP32;
- Potentiometer und Tasten;
- ein für den 3D-Druck ausgelegtes Gehäuse (PLA oder ein anderes Material).

## Dokumentation

- [Architektur und Zuständigkeiten der Komponenten](architecture.md)
- [Kommunikationsprotokoll mit CueMix 5](cuemix-protocol.md)
- [Hinweise zum Netzwerkprotokoll](network-protocol.md)
- [Projekt-Issues](https://github.com/edikabe/828-remote/issues)

Spezifikationen und Projektentscheidungen werden im weiteren Verlauf in Markdown-Dateien dokumentiert.
