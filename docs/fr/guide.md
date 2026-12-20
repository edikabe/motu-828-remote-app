# Commandes et diagnostic

[828 Remote](README.md) · [Serveur et API](server.md) · [Diagnostic des vumètres](meters.md)

←/→ parcourt les sorties ; ↑/↓ règle son volume, `m` bascule le mute de la sortie sélectionnée lorsque son état est connu, et `o` bascule MONITORING entre mono et stéréo. Le maintien de ↑/↓ répète toutes les 250 ms dès que le terminal signale la répétition et accélère jusqu’à 2/3/5 dB après 1/3/5 secondes ; Maj+↑/↓ ajuste de 3 dB. `q` ou Échap quitte. L’application mémorise le dernier panneau sélectionné et le restaure au prochain lancement ; au premier lancement, MONITORING est sélectionné. Si CueMix n’a pas encore signalé l’état initial d’une sortie, l’interface affiche `— dB` ou `?` ; les réglages de volume et bascules mute attendent un état connu, tandis que `mute`/`unmute` restent des commandes forcées explicites.

Le vumètre stéréo estime le niveau après atténuation sur MONITORING et les deux casques. Seul PHONES #2 est étalonné. L’échelle linéaire part de −60 dB. Les touches `-` et `+` règlent le plafond entre −40 et 0 dB (valeur initiale : 0 dB). Les 18 derniers dB sont orange, les 6 derniers rouges. `/ws/meters` transmet une activité relative de 0 à 100, pas des dB.

Appuie sur `t` pour ouvrir le sélecteur de thèmes. ↑/↓ permet de prévisualiser MOTU Midnight, Dracula, Nord, Gruvbox Dark et Tokyo Night sur toute l’interface ; Entrée enregistre le choix (`theme = "nord"`) dans `~/.config/remote-828.toml`, Esc annule.

La correspondance `dB = -trim` a été confirmée empiriquement par l’utilisateur pour MONITOR. L’utilisateur a confirmé les ID trim HP1 `1388000f`/`1388000b` et HP2 `1388000d`/`13880009`, ainsi que l’écriture des deux paramètres pour chaque sortie. La conversion dB casque reste provisoire.

```sh
mise install
mise run build
mise run app:launch --
mise run app:launch -- interactive
mise run app:launch -- trace
mise run app:launch -- trace --events
```

## Trace du protocole en direct

Lance `mise run app:launch -- trace` pour te connecter comme client WebSocket passif. La trace n’écrit aucun paramètre CueMix et ne s’intercale pas entre CueMix et son service. Par défaut, elle affiche toutes les trames binaires reçues en hexadécimal ; `--raw` sélectionne explicitement cette vue. Pour un affichage live plus lisible, lance `mise run app:launch -- trace --events` : il affiche les événements de paramètre candidats de cinq octets (`ID de 4 octets + valeur de 1 octet`), nomme les ID connus et conserve les ID inconnus. Les trames d’autres tailles sont masquées dans ce mode. C’est une heuristique basée sur les trames observées, pas une spécification officielle de MOTU ; la vue brute reste disponible pour tout inspecter.

Sur cette 828, deux clics sur le mute Headphones #1 ont produit ces événements d’état de cinq octets :

```text
04 04 00 0a 01
04 04 00 0a 00
```

L’utilisateur a également capturé ces événements en basculant le mute Headphones #2 :

```text
04 04 00 0c 01
04 04 00 0c 00
```

Cela confirme l’identifiant mute HP1 `0404000a` et les valeurs d’état observées sur cette carte. Le programme suit cet état et peut envoyer des écritures, mais leur effet matériel reste à tester. L’utilisateur a aussi capturé l’ID mute HP2 `0404000c` avec les valeurs `01` puis `00`, ce qui correspond au mapping `HP2 MUTE` de CueMix-Bridge ; le programme suit maintenant cet état. Par exemple, la vue filtrée nomme `0404000a` `PHONES #1 MUTE` et affiche sa valeur brute, tout en conservant les événements de cinq octets non reconnus pour la découverte du protocole :

```text
RX EVENT PHONES #1 MUTE [0404000a] = 0x01
RX EVENT PHONES #2 MUTE [0404000c] = 0x01
```

L’utilisateur a confirmé les trims Headphones #1 `1388000f`/`1388000b` et Headphones #2 `1388000d`/`13880009`, ainsi que l’écriture des deux paramètres pour chaque sortie. L’utilisateur confirme que HP1 n’a pas de contrôle mono ; aucun mapping mono HP2 n’est connu à ce stade. L’effet des écritures mute HP2 depuis le programme reste à tester sur la carte. L’utilisateur a confirmé l’identifiant MONITOR MONO `139a0000`, mais son effet/polarité matériel et l’identifiant mute MONITOR `139b0000` restent à vérifier. Les commandes `up`, `down`, `mute`, `unmute` et `toggle-mute` acceptent `--output`. Les commandes mono ciblent MONITORING.

Le numéro de série indiqué dans les exemples (`828E0000XX`) est fictif ; remplace-le par le tien avec `--serial` ou `MOTU_SERIAL`. L’application utilise par défaut `127.0.0.1:1281` :

```sh
mise run app:launch -- --host 192.168.1.20 --port 1281 --serial 828E0000XX interactive
mise run app:launch -- --host 127.0.0.1 --port 1281 --serial 828E0000XX up
mise run app:launch -- mute
mise run app:launch -- unmute
mise run app:launch -- toggle-mono
```

La configuration peut également être fournie par variables d’environnement :

```sh
export MOTU_HOST=127.0.0.1
export MOTU_PORT=1281
export MOTU_SERIAL=828E0000XX
mise run app:launch -- up
```

Remplace le numéro fictif par le tien. `MOTU_HOST`, `MOTU_PORT` et `MOTU_SERIAL` sont utilisés sauf si l’option CLI correspondante les remplace. Sinon, `MOTU_WS_URL='ws://127.0.0.1:1281/828E0000XX'` remplace l’URL complète, y compris les options de connexion CLI. Pour afficher l’aide : `mise run app:launch -- --help`.

Le contrôle MONITOR et les commandes `up` / `down` ont été confirmés fonctionnels par l’utilisateur sur sa 828. Les autres paramètres CueMix n’ont pas encore été validés. Voir les [notes sur le protocole de communication CueMix 5](cuemix-protocol.md).
