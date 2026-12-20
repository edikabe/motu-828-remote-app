# Bedienung und Diagnose

[828 Remote](README.md) · [Server und API (FR)](../fr/server.md)

←/→ wählt den Ausgang; ↑/↓ regelt dessen Lautstärke, `m` schaltet Mute des ausgewählten Ausgangs um, wenn sein Zustand bekannt ist, und `o` schaltet MONITORING zwischen Mono und Stereo. Beim Halten wiederholt ↑/↓ alle 250 ms, sobald das Terminal Tastenwiederholung meldet, und beschleunigt nach 1/3/5 Sekunden auf 2/3/5 dB; Umschalt+↑/↓ ändert den Pegel um 3 dB. Mit `q` oder Esc wird das Programm beendet. Die Anwendung merkt sich die zuletzt ausgewählte Anzeige und stellt sie beim nächsten Start wieder her; beim ersten Start wird MONITORING ausgewählt. Wenn CueMix den Anfangszustand eines Ausgangs noch nicht gemeldet hat, zeigt die Oberfläche `— dB` oder `?`; Lautstärkeänderungen und Mute-Umschaltungen warten auf einen bekannten Zustand, während `mute`/`unmute` ausdrücklich erzwungene Befehle bleiben.

Die Stereoanzeige schätzt den Pegel nach der Dämpfung für MONITORING und beide Kopfhörerausgänge. Nur PHONES #2 ist kalibriert. Die lineare Skala beginnt bei −60 dB. Mit `-` und `+` lässt sich die Obergrenze von −40 bis 0 dB einstellen (Startwert: 0 dB). Die oberen 18 dB sind orange, die letzten 6 rot. `/ws/meters` liefert relative Aktivität von 0 bis 100, keine dB-Werte.

Mit `t` öffnet sich die Farbauswahl. ↑/↓ zeigt MOTU Midnight, Dracula, Nord, Gruvbox Dark und Tokyo Night in der gesamten Oberfläche als Vorschau; Enter speichert die Auswahl (`theme = "nord"`) in `~/.config/remote-828.toml`, Esc bricht ab.

Der Benutzer hat die Zuordnung `dB = -trim` für MONITOR empirisch bestätigt. Der Benutzer hat die HP1-Trim-IDs `1388000f`/`1388000b` und HP2-IDs `1388000d`/`13880009` sowie das Schreiben beider Parameter für jeden Ausgang bestätigt. Die dB-Zuordnung für Kopfhörer bleibt vorläufig.

```sh
mise install
mise run build
mise run app:launch --
mise run app:launch -- interactive
mise run app:launch -- trace
mise run app:launch -- trace --events
```

## Live-Protokoll-Trace

Führe `mise run app:launch -- trace` aus, um eine passive WebSocket-Verbindung herzustellen. Der Trace schreibt keine CueMix-Parameter und schaltet sich nicht zwischen CueMix und dessen Dienst. Standardmäßig gibt er alle empfangenen Binärframes hexadezimal aus; `--raw` wählt diese Ansicht explizit. Für eine übersichtlichere Live-Ansicht dient `mise run app:launch -- trace --events`: Sie zeigt Kandidaten für Parameterereignisse mit fünf Byte (`4-Byte-ID + 1-Byte-Wert`), benennt bekannte IDs und zeigt unbekannte IDs ebenfalls an. Frames anderer Längen werden in dieser Ansicht ausgeblendet. Das ist eine Heuristik auf Grundlage der beobachteten Frames, keine offizielle MOTU-Spezifikation; im Rohmodus lässt sich alles untersuchen.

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

Der Benutzer hat die Headphones-#1-Trim-IDs `1388000f`/`1388000b` und Headphones-#2-IDs `1388000d`/`13880009` sowie das Schreiben beider Parameter für jeden Ausgang bestätigt. Laut Benutzer hat HP1 keine Mono-Steuerung; eine HP2-Mono-Zuordnung ist derzeit nicht bekannt. Die Wirkung von HP2-Mute-Schreibvorgängen aus der Anwendung muss noch an der Hardware getestet werden. Der Benutzer hat die MONITOR-MONO-ID `139a0000` bestätigt, aber ihre Hardwarewirkung/Polarität und die MONITOR-Mute-ID `139b0000` sind noch nicht verifiziert. Die Befehle `up`, `down`, `mute`, `unmute` und `toggle-mute` unterstützen `--output`. Die Mono-Befehle steuern MONITORING.

Die Beispiel-Seriennummer `828E0000XX` ist fiktiv; ersetze sie mit `--serial` oder `MOTU_SERIAL` durch deine eigene. Standardmäßig verwendet die Anwendung `127.0.0.1:1281`:

```sh
mise run app:launch -- --host 192.168.1.20 --port 1281 --serial 828E0000XX interactive
mise run app:launch -- --host 127.0.0.1 --port 1281 --serial 828E0000XX up
mise run app:launch -- mute
mise run app:launch -- unmute
mise run app:launch -- toggle-mono
```

Die Verbindung kann auch über Umgebungsvariablen konfiguriert werden:

```sh
export MOTU_HOST=127.0.0.1
export MOTU_PORT=1281
export MOTU_SERIAL=828E0000XX
mise run app:launch -- up
```

Die fiktive Seriennummer durch die eigene ersetzen. `MOTU_HOST`, `MOTU_PORT` und `MOTU_SERIAL` werden verwendet, sofern sie nicht durch die jeweilige CLI-Option überschrieben werden. Alternativ überschreibt `MOTU_WS_URL='ws://127.0.0.1:1281/828E0000XX'` die vollständige URL (einschließlich der CLI-Verbindungsoptionen). Hilfe gibt es mit `mise run app:launch -- --help`.

Die MONITOR-Steuerung und die Befehle `up` / `down` wurden vom Benutzer auf seiner 828 als funktionsfähig bestätigt. Andere CueMix-Parameter wurden noch nicht überprüft. Weitere Informationen enthalten die [CueMix-5-Protokollnotizen](cuemix-protocol.md).
