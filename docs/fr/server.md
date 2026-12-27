# Serveur local REST et WebSocket

[Accueil](../../README.md) · [Diagnostic des vumètres](meters.md)

Lancez CueMix, puis `cargo run -- serve` (les options de connexion CueMix habituelles restent disponibles). Ce mode écoute uniquement sur `127.0.0.1:8280`, sans authentification : ne l’exposez pas au réseau et ne l’utilisez que sur une machine de confiance. Arrêtez-le avec Ctrl-C. Le mode interactif reste le comportement par défaut.

**Attention : le volume après écriture est une estimation, pas une confirmation du matériel.** Il peut différer du volume réel ; les commandes relatives suivantes utilisent cette estimation. Un contrôle externe peut entrer en concurrence avec le serveur et son changement peut être écrasé. Vérifiez le matériel, notamment avant une augmentation du volume.

```sh
curl -X POST http://127.0.0.1:8280/volume/monitors12 \
  -H 'Content-Type: application/json' -d '{"db":-3}'
```

Les sorties sont `monitors12`, `headphones1`, `headphones2`, `line12`, `line34`, `line56`, `line78` et `line910`. Pour `POST` (variation relative), `db` est un entier non nul de -100 à 100 : positif pour augmenter, négatif pour diminuer. Le réglage est borné entre -100 et 0 dB. Le minimum s’affiche comme `-∞` ; l’API conserve la valeur numérique `-100` (trim 100). Une variation relative de -100 dB reste un nombre. Les requêtes sont traitées en série ; tant que CueMix n’a pas transmis le volume initial de la sortie, le serveur répond 409 (`unknown_volume`) sans écrire. Une réponse 200 contient `status` (`sent` ou `limit`) et le `trim` estimé (atténuation positive en dB). `sent` signifie seulement que les trames ont été envoyées, pas que le matériel a confirmé le réglage. La conversion en dB des casques reste provisoire.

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

Chaque paire `[gauche,droite]` indique une activité relative entière de 0 (silence) à 100, pas des dB. Pour MAIN OUT 1–2 et les quatre paires LINE OUT de 3–4 à 9–10, le décodage reste à implémenter : `null` indique une mesure absente, pas un silence. Côté navigateur, laissez les indicateurs éteints avant la première trame et éteignez-les après environ 750 ms sans message ou à la déconnexion.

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

<a id="launchd"></a>

### Démarrage automatique avec launchd (macOS)

Le LaunchAgent `com.remote-828.server` démarre **à l’ouverture de votre session graphique**, pas avant la connexion à macOS. Il lance `~/.local/bin/remote-828 serve` sans terminal, sans `sudo` et sans dépendre de Mise au démarrage. Il ne lance pas l’interface de CueMix 5. Si le service CueMix n’est pas prêt ou si sa connexion se ferme, `serve` sort en erreur et `launchd` réessaie. Les démarrages sont espacés d’au moins 30 secondes (`ThrottleInterval`), pas nécessairement 30 secondes après chaque panne.

**Installation ou mise à jour** depuis la racine du dépôt, avec Mise, Rust et Python 3.9 ou ultérieur :

1. Configurez la carte dans `mise.local.toml` (ignoré par Git). Si la section `[env]` existe, complétez-la au lieu de la dupliquer :

   ```toml
   [env]
   MOTU_SERIAL = "VOTRE_SERIE"
   ```

2. Arrêtez tout serveur lancé manuellement avec Ctrl-C dans son terminal. Une seule instance peut écouter sur `127.0.0.1:8280`. Les clients se déconnectent brièvement pendant la bascule.
3. Exécutez `mise run server:install`. Cette tâche compile le binaire optimisé, l’installe et démarre l’agent immédiatement. Relancez-la après un changement du code, du script ou de la configuration de la carte. Un simple `restart` ne recompile rien et ne relit pas `mise.local.toml`.

La configuration est copiée en clair dans `~/Library/LaunchAgents/com.remote-828.server.plist` (permissions `0600`). Ne partagez pas ce fichier. Seules les variables `MOTU_SERIAL`, `MOTU_HOST`, `MOTU_PORT` et `MOTU_WS_URL` sont reprises. Une URL CueMix complète (`MOTU_WS_URL`) remplace les trois autres paramètres. `MOTU_PORT` concerne **CueMix**, pas l’API du serveur.

**Vérifier sans modifier le son** :

```sh
mise run server:status
lsof -nP -iTCP:8280 -sTCP:LISTEN
tail -n 20 ~/Library/Logs/remote-828/server.err.log
```

Le PID de `remote-828` sur `127.0.0.1:8280` doit correspondre à celui de l’agent. Un agent chargé sans processus peut attendre une relance. Vérifiez alors la connexion de la carte, le service CueMix, le numéro de série et la disponibilité du port. Consultez aussi `~/Library/Logs/remote-828/server.log`. Dans le plugin Stream Deck, conservez `ws://127.0.0.1:8280` puis vérifiez l’indication **828 Remote en ligne** et la sortie affichée.

| Tâche Mise | Effet |
| --- | --- |
| `mise run server:stop` | Arrête et désactive l’agent, y compris à la prochaine ouverture de session. |
| `mise run server:start` | Réactive et démarre l’agent installé. |
| `mise run server:restart` | Recharge l’agent avec le binaire et les paramètres installés. |
| `mise run server:uninstall` | Arrête et supprime le plist. Le binaire, les journaux et `mise.local.toml` sont conservés. |

Pour revenir temporairement à `cargo run -- serve`, utilisez `server:stop` avant de lancer la commande. Après Ctrl-C, utilisez `server:start`.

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
