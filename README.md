# 828-remote — network remote for the MOTU 828

**Languages:** English · [Français](docs/fr/README.md) · [Español](docs/es/README.md) · [Deutsch](docs/de/README.md)

<p align="center">
  <img src="https://cdn-data.motu.com/django_prod/filer_public/47/c7/47c7aa30-d21f-4d4f-954f-8c663ecf3644/828-hero-on-black-bkgnd2.jpg" width="800" alt="MOTU 828 audio interface">
</p>
<p align="center"><sub>Official product image: <a href="https://motu.com/en-us/products/828/">MOTU 828 product page</a></sub></p>

## Overview

This project aims to build a remote control for the recent (2024) MOTU 828, not the older model. The long-term goal is to control the audio interface over a network.

<p align="center">
  <img src="docs/terminal.webp" width="680" alt="828 Remote in the terminal: PHONES #2 at −18 dB, stereo meters active, mute off">
</p>

## How 828 Remote fits in

Run `828-remote` to control the 828 from the terminal, or `828-remote serve` to let the [local 3D controller](https://github.com/edikabe/motu-828-physical-remote) send commands and receive updates. Both modes talk to CueMix 5. The server listens only on `127.0.0.1:8280`.

```mermaid
flowchart LR
    ui["Local 3D controller"] <--> relay["Node.js relay"]
    relay <-->|WebSocket| api
    clients["Local API clients"] <-->|REST / WebSocket| api
    subgraph remote["828 Remote · Rust"]
        tui["Terminal"]
        api["serve"]
    end
    tui <--> cue["CueMix 5"]
    api <--> cue
    cue <--> motu["MOTU 828"]
```

## Acknowledgements

A big thank-you to the community project [CueMix-Bridge](https://github.com/RadekPilich/CueMix-Bridge). Its code provided valuable information about the CueMix protocol and message formats. CueMix-Bridge is unofficial, and MOTU does not document or guarantee this protocol. See the [CueMix 5 protocol notes](docs/en/cuemix-protocol.md) for technical details and limitations.

## First step: local Rust prototype

The **828-remote** program connects to CueMix 5's WebSocket. The Cargo package is named `remote-828` because Rust package names cannot start with a digit. With no command, it opens a compact, centered Ratatui output carousel for MONITORING, PHONES #1, PHONES #2, and the LINE OUT pairs 1-2, 3-4, 5-6, 7-8, and 9-10, with a cyan partial-arc dB gauge inspired by the 828 front-panel output dial. The arc shows the volume setting; a centered vertical stereo VU meter replaces the unused input/output tabs and shows live levels on a provisional non-linear dB scale (−∞, −48, −24, −12, 0), with intentionally more display space for the higher dB ranges. Mute/Mono status is specific to the selected output. Use ←/→ to cycle through outputs; ↑/↓ adjusts the selected output when its trim is known; HP1 and HP2 use their confirmed trim mappings, `m` toggles mute for the selected output when its state is known, and `o` toggles MONITORING mono/stereo. The UI marks MONO unavailable on both headphone outputs: HP1's lack of mono control is user-confirmed, and no HP2 mono mapping is currently known. Holding ↑/↓ accelerates in 250 ms repeats after the terminal reports key repeat, reaching 2/3/5 dB steps after 1/3/5 seconds; Shift+↑/↓ adjusts by 3 dB. Press `q` or Esc to quit. The app remembers the last selected panel and restores it on the next launch; the first launch defaults to MONITORING. If CueMix has not reported an output's initial state, the panel shows `— dB` or `?`; volume adjustments and mute toggles wait for known state, while explicit `mute`/`unmute` commands remain force commands.

The `dB = -trim` mapping was empirically confirmed by the user for MONITOR on their 828. The user confirmed the HP1 trim IDs `1388000f`/`1388000b` and HP2 IDs `1388000d`/`13880009`, including paired writes. The headphone dB relationship remains provisional. These are observations, not an official MOTU protocol specification.

```sh
mise install
mise run build
mise run app:launch --
mise run app:launch -- interactive
mise run app:launch -- trace
mise run app:launch -- trace --events
```

`mise run release` builds the optimized binary and installs it at `~/.local/bin/remote-828`.

## Runtime language

The interface and command-line messages support English, French, Spanish, and German (English is the fallback). Language is autodetected using `LC_ALL`, then `LC_MESSAGES`, then `LANG`; locale suffixes such as `fr_CA.UTF-8` are normalized. On first startup, the app creates `~/.config/remote-828.toml` with the language setting commented out, so system autodetection remains active. Existing `remote-28.toml` files are renamed automatically if the new file does not exist. To force a language, uncomment `language = "fr"` or set it to `en`, `es`, or `de`. A missing or unsupported setting leaves autodetection in effect.

In the panel picker, press Space to toggle outputs, Enter to save the selection, and Esc to cancel. The selected outputs are stored in the same config file, and arrow-key navigation cycles only through them. At least one output must remain enabled. The equivalent config setting is `outputs = ["monitors12", "headphones1"]`; valid identifiers are `monitors12`, `headphones1`, `headphones2`, `line34`, `line56`, `line78`, and `line910`. Each LINE OUT pair has one volume control. Mute controls are available for all LINE OUT pairs; their observed IDs are `04040000` (1-2), `04040002` (3-4), `04040004` (5-6), `04040006` (7-8), and `04040008` (9-10). Hardware write effects for the newly mapped pairs still need confirmation (see [TODO](TODO.md)). If the two channels differ, press `a` on that panel to align both to the quieter level before using the arrow keys.

Press `t` to open the color-theme picker. Use ↑/↓ to preview MOTU Midnight, Dracula, Nord, Gruvbox Dark, and Tokyo Night on the full interface; Enter saves the selection as `theme = "nord"` in `~/.config/remote-828.toml`, while Esc cancels.

## Serveur REST et WebSocket local (optionnel)

Lancez CueMix, puis `cargo run -- serve` (les options de connexion CueMix habituelles restent disponibles). Ce mode écoute uniquement sur `127.0.0.1:8280`, sans authentification : ne l’exposez pas au réseau et ne l’utilisez que sur une machine de confiance. Arrêtez-le avec Ctrl-C. Le mode interactif reste le comportement par défaut.

**Attention : le volume après écriture est une estimation, pas une confirmation du matériel.** Il peut différer du volume réel ; les commandes relatives suivantes utilisent cette estimation. Un contrôle externe peut entrer en concurrence avec le serveur et son changement peut être écrasé. Vérifiez le matériel, notamment avant une augmentation du volume.

```sh
curl -X POST http://127.0.0.1:8280/volume/monitors12 \
  -H 'Content-Type: application/json' -d '{"db":-3}'
```

Les sorties sont `monitors12`, `headphones1`, `headphones2`, `line34`, `line56`, `line78` et `line910`. Pour `POST` (variation relative), `db` est un entier non nul de -100 à 100 : positif pour augmenter, négatif pour diminuer. Le réglage est borné entre -100 et 0 dB. Le minimum s’affiche comme `-∞` ; l’API conserve la valeur numérique `-100` (trim 100). Une variation relative de -100 dB reste un nombre. Les requêtes sont traitées en série ; tant que CueMix n’a pas transmis le volume initial de la sortie, le serveur répond 409 (`unknown_volume`) sans écrire. Une réponse 200 contient `status` (`sent` ou `limit`) et le `trim` estimé (atténuation positive en dB). `sent` signifie seulement que les trames ont été envoyées, pas que le matériel a confirmé le réglage. La conversion en dB des casques reste provisoire.

Pour un potentiomètre, `PUT` fixe une **cible absolue** en dB (entier de -100 à 0, où 0 est le maximum). Par exemple, uniquement si le casque est actuellement **plus fort** que -60 dB :

```sh
curl -X PUT http://127.0.0.1:8280/volume/headphones2 \
  -H 'Content-Type: application/json' -d '{"db":-60}'
```

Le serveur conserve la dernière cible d’une suite de `PUT` déjà en attente pour la même sortie, dans l’ordre d’arrivée dans la file. Un `POST` ou un changement de sortie interrompt le regroupement. Une cible remplacée reçoit 200 avec `status: "superseded"` et `trim: null`. Une cible déjà égale à l’estimation reçoit `unchanged`, sans écriture. Les mêmes contrôles de volume initial et de cohérence s’appliquent aux deux méthodes.

Il n’y a pas de temporisation : des requêtes successives attendant chacune leur réponse ne sont pas regroupées. Côté télécommande, gardez une seule requête en vol et, pendant son envoi, retenez uniquement la dernière position à transmettre ensuite. Cela évite aussi qu’une ancienne cible arrive après la dernière.

**Sorties LINE OUT** : le serveur écrit la même atténuation sur les deux canaux de la paire, sans conserver d’écart. Les identifiants ci-dessous proviennent des changements observés après l’initialisation de CueMix ; leur ordre ne présume pas du câblage gauche/droite.

| Paire | Cible API | Paramètres de volume |
|---|---|---|
| 1-2 | `line12` | `1388000c`, `13880008` |
| 3-4 | `line34` | `13880001`, `13880003` |
| 5-6 | `line56` | `13880005`, `13880007` |
| 7-8 | `line78` | `13880006`, `13880004` |
| 9-10 | `line910` | `13880002`, `13880000` |

Pour 1-2, les identifiants proviennent de la trace fournie et l’utilisateur a confirmé le fonctionnement des écritures sur sa 828 ; la conversion en dB reste à vérifier. La sélection des sorties déjà enregistrée doit être modifiée dans le sélecteur pour ajouter 1-2.

Aucune écriture au démarrage. Si les deux niveaux sont connus mais différents, la TUI affiche les deux niveaux : appuyez sur `a` pour aligner les deux sorties sur la plus faible. L’API accepte alors les consignes absolues (`PUT` ou `set`) mais refuse les variations relatives. Vérifiez les deux niveaux avant de choisir la cible : elle peut augmenter le volume de l’un des canaux. Tant qu’un niveau manque, aucune écriture n’est possible. Dans la TUI, `m` commande le mute de toutes les paires LINE OUT : 1-2 (`04040000`), 3-4 (`04040002`), 5-6 (`04040004`), 7-8 (`04040006`) et 9-10 (`04040008`) ; 1 = muet, 0 = actif. Les écritures des mappings nouvellement observés restent à vérifier sur le matériel. Le mono et les vumètres des sorties LINE OUT ne sont pas confirmés.

Pour chaque casque, les deux canaux doivent d’abord avoir chacun une valeur connue et identique ; sinon le serveur refuse le réglage avec 409 (`unknown_volume`). Après un envoi réussi, les deux canaux sont estimés à la valeur demandée, sans attendre d’écho : les requêtes suivantes restent possibles. Les événements reçus ultérieurement actualisent l’estimation ; si les canaux diffèrent, les réglages sont refusés jusqu’à ce qu’ils concordent. Les événements ne sont pas corrélés aux écritures et ne constituent pas une confirmation. Les messages CueMix déjà disponibles sont traités avant les requêtes, mais un changement externe peut survenir après cette lecture et avant l’écriture : l’estimation peut alors être périmée et écraser ce changement. Un flux continu de messages peut retarder les requêtes. En cas d’échec ou de délai d’écriture dépassé (deux secondes pour l’ensemble des trames, y compris les réponses Pong), ou de déconnexion CueMix, le serveur s’arrête ; une écriture peut avoir été partiellement ou entièrement reçue, notamment sur un casque. Une réponse d’erreur n’est pas garantie : vérifiez le matériel avant de le relancer. Une requête annulée avant son traitement est ignorée ; une annulation après le début du traitement n’annule pas l’écriture.

Le serveur refuse tout en-tête `Origin` et exige `Host: localhost:8280` ou `Host: 127.0.0.1:8280` (403 sinon). Réponses possibles aussi : 400 pour une valeur invalide, 404 pour une sortie inconnue, 503 en cas d’indisponibilité.

### Piloter le volume par WebSocket

Le même processus `serve` accepte aussi `ws://127.0.0.1:8280/ws`. Une connexion cliente suffit pour les huit sorties. REST et WebSocket partagent la file de commandes, l’estimation du volume et la connexion vers CueMix. Les restrictions `Host` et `Origin` restent en vigueur : utilisez un client natif sans en-tête `Origin`, pas une page web.

Envoyez un objet JSON par message texte. Choisissez un `id` entier non négatif distinct par commande en attente. Il permet de reconnaître la réponse du serveur, pas de corréler une écriture avec un événement matériel.

```json
{"id":1,"action":"set","output":"headphones2","db":-60}
```

Exemple de réponse :

```json
{"id":1,"status":"sent","trim":60}
```

- `set` correspond au `PUT` absolu (-100 à 0 dB). Les cibles consécutives pour la même sortie déjà en file peuvent être remplacées par la dernière (`superseded`).
- `adjust` correspond au `POST` relatif (-100 à 100 dB, sauf 0). Par exemple, `{"id":2,"action":"adjust","output":"headphones2","db":-1}` baisse le volume de 1 dB. Ne rejouez pas automatiquement une variation après une perte de connexion : elle a peut-être déjà été appliquée.

Le serveur traite jusqu’à 32 demandes en vol par connexion et répond dans l’ordre des messages. Taille maximale : 4 Kio par message. Un message binaire ou un JSON non conforme reçoit `{"id":null,"status":"invalid_payload","trim":null}`. Une sortie inconnue (`unknown_output`), une valeur hors plage (`invalid_db`) ou un état inconnu (`unknown_volume`) conservent l’`id` de la demande valide.

Les réponses sur `/ws` sont destinées au demandeur. Une réponse `sent` ne confirme pas le volume matériel.

### Piloter et observer MUTE et MONO

Sur `/ws`, envoyez `{"id":3,"action":"setMute","output":"headphones1","enabled":true}` pour l’une des huit sorties ou `{"id":4,"action":"setMono","output":"monitors12","enabled":false}` pour le monitoring uniquement. Réponse : `{"id":3,"status":"sent","trim":null}`. Aucune écriture au démarrage, ni si la valeur correspond déjà à l’état courant, éventuellement estimé (`unchanged`), inconnue (`unknown_state`), le mode indisponible (`unsupported`) ou la demande invalide (`invalid_payload`).

`/ws/modes` est en lecture seule, avec les mêmes restrictions `Host` et `Origin`. À la connexion puis à chaque changement, il publie les huit sorties, chacune sous la forme `"monitors12":{"mute":true,"mono":false}`. Un état inconnu vaut `null`, tout comme `mono` hors monitoring. CueMix ne renvoie pas toujours les écritures à l’émetteur. Après un envoi réussi (`sent`), le serveur publie donc la valeur demandée comme estimation et l’utilise pour la commande suivante. Les événements CueMix ultérieurs font foi. Un mute estimé n’est pas une confirmation matérielle.

### Observer les volumes sur dix connexions

Avec le serveur lancé, exécutez `mise run ws:watch` dans un autre terminal. Le client ouvre dix connexions en lecture seule à `ws://127.0.0.1:8280/ws/watch`. Il affiche une ligne par message, sans modifier le volume. Changez un réglage dans CueMix ou via REST ou WebSocket. Arrêtez le client avec Ctrl-C.

```text
[WS 01] {"monitors12":-42,"headphones1":null,"headphones2":-61,"line34":-45,"line56":-30,"line78":null,"line910":-50,"line12":null}
```

Chaque connexion reçoit immédiatement les huit volumes en dB, puis les changements des valeurs publiées. Une sortie reste à `null` jusqu’à sa première valeur cohérente. Si ses canaux divergent ensuite, `/ws/watch` conserve la dernière valeur cohérente sans bloquer les autres sorties. Cette valeur peut donc devenir obsolète ; les commandes relatives sont refusées tant que les canaux divergent. Après une commande, la valeur est estimée. En rafale, un observateur lent peut manquer des valeurs intermédiaires. Les dix connexions partagent toujours la seule connexion du serveur à CueMix.

### Observer les niveaux stéréo

`/ws/meters` est facultatif et en lecture seule. Il partage la connexion CueMix et applique les mêmes restrictions que `/ws/watch` (notamment, pas d’en-tête `Origin`). À chaque connexion, il attend la prochaine trame valide sans rejouer les anciens niveaux. Chaque trame, même identique, publie un instantané JSON. Un client lent peut manquer des trames intermédiaires.

```json
{"monitors12":[100,50],"headphones1":[0,0],"headphones2":[25,75],"line12":null,"line34":null,"line56":null,"line78":null,"line910":null}
```

Chaque paire `[gauche,droite]` indique une activité relative entière de 0 (silence) à 100, pas des dB. Les sorties sans mesure valent `null`. Côté navigateur, laissez les indicateurs éteints avant la première trame et éteignez-les après environ 750 ms sans message ou à la déconnexion.

### Journaux du serveur

```sh
mise run app:launch -- serve --no-logs
mise run app:launch -- serve --log-level debug
```

Les journaux `REST`, `WS client`, `API` et `CueMix` vont sur la sortie d’erreur. Chaque niveau inclut les précédents :

- `off` (ou `--no-logs`) : aucun journal. Une erreur fatale reste affichée si le programme s’arrête.
- `error` : erreurs de communication et réponses HTTP 5xx.
- `warn` : requêtes refusées (HTTP 4xx).
- `info` (par défaut) : connexion CueMix et adresses d’écoute REST et WebSocket.
- `debug` : requêtes, sorties, valeurs, résultats, événements CueMix décodés et écritures.
- `trace` : Ping/Pong et trames non décodées, sans leur contenu.

Même en `trace`, les journaux n’incluent ni l’URL CueMix, ni les en-têtes, ni les corps de requête bruts. Les écritures sont annoncées avant leur envoi et ne confirment pas leur réception par le matériel.

### Lancer le serveur en arrière-plan avec launchd (macOS)

Définissez un numéro de série réel ou une URL CueMix complète, puis installez l’agent. Cette tâche compile aussi le binaire release et l’installe dans `~/.local/bin` :

```sh
MOTU_SERIAL=VOTRE_SERIE mise run server:install
# ou : MOTU_WS_URL='ws://127.0.0.1:1281/VOTRE_SERIE' mise run server:install
```

L’agent démarre aussitôt et sera chargé à la prochaine ouverture de session. Les variables `MOTU_*` présentes à l’installation sont enregistrées dans le plist ; relancez `server:install` pour les modifier. Gérez-le avec `mise run server:status`, `server:restart`, `server:stop`, `server:start` et `server:uninstall`. `stop` le désactive jusqu’à `start`. Les journaux sont dans `~/Library/Logs/remote-828/`. Le serveur ne redémarre pas automatiquement après une sortie en erreur : démarrez-le lorsque CueMix est prêt.

### Tester le volume avec Mise

Démarrez `mise run app:launch -- serve` dans un terminal. Dans un autre, choisissez **une** commande. Ces tests agissent sur la 828 : vérifiez le niveau de départ avant un `PUT`, qui peut augmenter le volume dès la première requête.

```sh
mise run rest:once POST headphones2 -1        # baisser de 1 dB
mise run rest:once PUT headphones2 -60        # fixer à -60 dB
mise run rest:loop POST headphones2 -1 5 100  # 5 baisses de 1 dB, pause de 100 ms
mise run rest:loop PUT headphones2 -60 -65 20 # -60, -61, …, -65 dB, pause de 20 ms
```

La boucle `POST` accepte 1 à 100 répétitions. La boucle `PUT` avance de 1 dB dans un sens ou l’autre, bornes incluses. La pause finale en argument est facultative (0 à 60000 ms, 0 par défaut). Chaque appel attend la réponse précédente et la boucle s’arrête à la première erreur. Pour simuler des consignes déjà en file sans toucher au matériel : `cargo test pot_burst -- --nocapture`.

Pour tester WebSocket, chaque tâche ouvre une seule connexion. Vérifiez le niveau de départ avant un `set` : la première cible peut augmenter le volume.

```sh
mise run ws:once adjust headphones2 -1
mise run ws:once set headphones2 -60
mise run ws:loop adjust headphones2 -1 5 100
mise run ws:loop set headphones2 -60 -65 20
mise run ws:loop set headphones2 -60 -65
```

La dernière commande envoie les six cibles sans attendre les réponses, puis les lit par `id`. Le nombre de cibles effectivement regroupées dépend de la vitesse de traitement. Avec une pause positive (en ms), ou pour `adjust`, le client attend chaque réponse avant de continuer. Une erreur n’annule pas les commandes déjà envoyées.

## Diagnostic passif des vumètres

Depuis ce dépôt, avec Python 3 et les mêmes variables `MOTU_*` que l’application :

```sh
mise run debug:meters
# Ou hors ligne, avec deux fichiers produits par « trace --raw » :
mise run debug:meters -- analysis/trace-sans-son.txt analysis/trace-phones2.txt
```

En direct, **Entrée** lance chaque prise de 75 trames (environ 5 s). Attendre la fin de A avant de modifier le signal, puis le stabiliser avant de lancer B. Chaque prise ouvre un client `trace --raw` distinct vers CueMix. Aucune commande audio, aucun redémarrage du serveur, aucun enregistrement sur disque. **Ctrl+C** pour arrêter.

- **Avant ou après atténuation ?** Utiliser un signal faible et constant sur PHONES #2, casque retiré. Pour B, baisser uniquement son volume, sans changer la source. Refaire le test en sens inverse à niveau sûr. Chercher les octets qui suivent le réglage de manière reproductible.
- **Sorties LINE OUT** : enceintes coupées, comparer silence (A) et signal faible envoyé uniquement vers la paire étudiée (B). Refaire séparément à gauche et à droite, puis sur une autre sortie pour distinguer les octets communs, notamment 4–5. Ne pas déduire le routage d’un simple MUTE.

Le tableau compare les 132 octets des trames `17 70` : position à partir de zéro, min/médiane/max bruts et écart des médianes B−A. Les 66 paires incluent l’en-tête ; leur regroupement ne prouve pas qu’elles sont stéréo. Les paires constantes non attribuées sont masquées (ajouter `--all` après `--` pour tout voir). Sur les trois sorties connues, une valeur plus élevée signifie moins d’activité, pas un nombre de dB. Un écart proche de zéro ne suffit pas à démontrer l’absence d’un vumètre post-atténuation.

## Live protocol trace

Run `mise run app:launch -- trace` to connect as a passive WebSocket client. Trace does not write CueMix parameters or sit between CueMix and the service. By default it prints every received binary frame in hexadecimal; `--raw` explicitly selects this view. For a quieter live view, use `mise run app:launch -- trace --events`: it prints five-byte parameter-event candidates (`4-byte ID + 1-byte value`), labels known IDs, and keeps unknown IDs visible. Other frame lengths are hidden in this mode. This is a heuristic for the observed protocol, not an official MOTU specification; use raw mode to inspect everything.

On this 828, clicking the Headphones #1 mute twice produced these five-byte state events:

```text
04 04 00 0a 01
04 04 00 0a 00
```

The user also captured these events while toggling Headphones #2 mute:

```text
04 04 00 0c 01
04 04 00 0c 00
```

This confirms the HP1 mute parameter ID `0404000a` and the observed state values on this device. The app tracks the state and can send writes, though app-side mute effects still need hardware testing. The user also captured HP2 mute events `0404000c` with values `01` then `00`; this matches CueMix-Bridge's `HP2 MUTE` mapping, and the app tracks it. The filtered view now labels it:

```text
RX EVENT PHONES #2 MUTE [0404000c] = 0x01
```

The filtered view also labels `0404000a` as `PHONES #1 MUTE` and preserves unknown five-byte IDs for discovery:

```text
RX EVENT PHONES #1 MUTE [0404000a] = 0x01
```

The user confirmed the Headphones #1 trim IDs `1388000f`/`1388000b` and Headphones #2 trim IDs `1388000d`/`13880009`, including paired writes. The user confirms HP1 has no mono control; no HP2 mono mapping is currently known. HP2 mute writes from the app also still need a hardware test. The user confirmed the MONITOR MONO ID `139a0000`, but its hardware effect/polarity and the MONITOR mute ID `139b0000` remain unverified. One-shot `up`, `down`, `mute`, `unmute` and `toggle-mute` accept `--output` (default `monitors12`); `mono-on`, `mono-off` and `toggle-mono` target MONITOR. `toggle-mute` requires a known mute state, whereas `mono-on` and `mono-off` send explicit values without requiring an initial mono state. Volume supports `monitors12`, `headphones1`, `headphones2`, `line12`, `line34`, `line56`, `line78` and `line910`. LINE OUT volume changes require both channels to be known and equal. After sending a volume change, the CLI exits without waiting for hardware confirmation; a successful send does not confirm the resulting hardware level. Mute is available for `monitors12`, `headphones1`, `headphones2` and all LINE OUT pairs. The observed LINE OUT mute IDs are `04040000` (`line12`), `04040002` (`line34`), `04040004` (`line56`), `04040006` (`line78`) and `04040008` (`line910`). Newly mapped LINE OUT writes still need hardware verification.

The example device serial is the fictional placeholder `828E0000XX`; replace it with your own serial using `--serial` or `MOTU_SERIAL`. The application defaults to `127.0.0.1:1281`:

```sh
mise run app:launch -- --host 192.168.1.20 --port 1281 --serial 828E0000XX interactive
mise run app:launch -- --host 127.0.0.1 --port 1281 --serial 828E0000XX up
mise run app:launch -- up --output headphones1
mise run app:launch -- mute --output line34
mise run app:launch -- unmute
mise run app:launch -- toggle-mute --output headphones1
mise run app:launch -- mono-on
mise run app:launch -- mono-off
mise run app:launch -- toggle-mono
```

Connection settings can be supplied through environment variables:

```sh
export MOTU_HOST=127.0.0.1
export MOTU_PORT=1281
export MOTU_SERIAL=828E0000XX
mise run app:launch -- up
```

Replace the fictional serial with your own. `MOTU_HOST`, `MOTU_PORT`, and `MOTU_SERIAL` are used unless overridden by the corresponding CLI options. Alternatively, `MOTU_WS_URL='ws://127.0.0.1:1281/828E0000XX'` overrides the complete URL (including CLI connection options). For help, run `mise run app:launch -- --help`.

The MONITOR control and the `up`/`down` commands have been confirmed working by the user on their 828. Other CueMix parameters have not yet been validated. See the [CueMix 5 communication protocol](docs/en/cuemix-protocol.md).

## Long-term goal

Build a physical remote with components such as:

- an ESP32;
- potentiometers and buttons;
- a 3D-printed enclosure (PLA or another material).

## Documentation

- [Architecture and component responsibilities](docs/en/architecture.md)
- [CueMix 5 communication protocol](docs/en/cuemix-protocol.md)
- [Network protocol notes](docs/en/network-protocol.md)
- [Project issues](https://github.com/edikabe/828-remote/issues)

Project specifications and decisions will be recorded in Markdown files as the project evolves.
