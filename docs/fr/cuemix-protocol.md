# Protocole de communication avec le démon CueMix 5

## Périmètre

`828-remote` ne communique pas directement avec la MOTU 828. Il se connecte au service WebSocket local (démon) utilisé par CueMix 5, qui relaie ensuite les réglages vers l’interface. L’endpoint utilisé par le prototype est de la forme `ws://127.0.0.1:1281/<numéro-de-série>` ; le numéro de série est un paramètre de routage, pas un secret d’authentification.

MOTU documente le contrôle de la 828 avec CueMix 5 sur le réseau local, mais ne publie pas de spécification pour ce WebSocket local ni pour ses trames binaires. L’endpoint en loopback ne prouve pas qu’un client distant puisse joindre directement ce service. Le prototype doit donc être lancé sur la machine où CueMix 5 fonctionne ; toute utilisation avec un hôte distant reste à vérifier.

## Messages observés

Les messages binaires observés utilisent un identifiant de paramètre sur quatre octets. Une écriture simple a la forme :

```text
[identifiant (4 octets)] [00] [taille du payload (1 octet)] [valeur]
```

Pour le trim MONITOR, le prototype envoie une valeur sur un octet :

```text
13 93 00 00 00 01 <trim>
```

Les événements des paramètres reconnus par le programme comportent cinq octets : l’identifiant sur quatre octets, puis la valeur sur un octet. Ce format est observé et implémenté pour les paramètres utilisés par le prototype ; il ne constitue pas une grammaire générale officiellement publiée par MOTU.

## Trames de vumètre relatif des sorties

Trois captures isolant les sorties sur la 828 de l’utilisateur ont révélé des trames binaires de 132 octets commençant par `17 70`. Lorsqu’un seul chemin de sortie était actif, ces paires d’octets variaient avec le son tandis que les autres restaient à `ff ff` :

| Sortie | Positions des octets de la trame (à partir de 0) |
|---|---|
| MONITOR, gauche/droite | 80–81 |
| Headphones #1, gauche/droite | 90–91 |
| Headphones #2, gauche/droite | 92–93 |

`ff ff` a été observé lorsqu’une paire n’avait pas de signal actif ; l’application affiche alors le vumètre vide. Les octets 4–5 variaient également dans chaque capture, mais ne sont attribués à aucune sortie. Pour les octets différents de `ff`, plus la valeur brute est petite, plus la barre est longue. L’interface convertit l’octet brut en pourcentage relatif linéaire, puis estime provisoirement `dB = pourcentage − 100`, d’après l’observation de l’utilisateur : une lecture de 75 % correspondait à −25 dB dans CueMix. Elle place ensuite cette estimation sur une échelle non linéaire inspirée de la capture, en donnant volontairement plus de place aux niveaux élevés : 0 % (−∞), 18 % (−48 dB), 54 % (−24 dB), 78 % (−12 dB), 100 % (0 dB). Cette correspondance visuelle reste approximative et n’est pas une spécification MOTU officielle. Cette structure a été observée par l’utilisateur et ne constitue pas une spécification MOTU officielle.

## Paramètres actuellement utilisés

| Paramètre | Identifiant | Encodage / état | Validation |
|---|---|---|---|
| Trim MONITOR | `13930000` | Valeur sur 1 octet, bornée à 0–100 ; plus le trim est bas, plus le niveau est fort | Confirmé fonctionnel par l’utilisateur sur sa 828 |
| MONITOR mono/stéréo | `139a0000` | Valeur binaire observée dans l’événement ; bascule autorisée uniquement si l’état est connu | Identifiant confirmé par l’utilisateur ; polarité et effet matériel restent à vérifier |
| Mute MONITOR | `139b0000` | Valeur binaire observée dans l’événement ; bascule autorisée uniquement si l’état est connu | Identifiant, polarité et effet matériel restent à vérifier |
| Trim Headphones #1 | `1388000f`, `1388000b` | Mapping confirmé par l’utilisateur, issu des deux ID `PHONES 1` de CueMix-Bridge ; le programme écrit les deux ID avec le même trim 0–100 | L’utilisateur confirme que les deux ID et leur écriture conjointe fonctionnent sur sa 828 ; la conversion dB reste provisoire |
| Mute Headphones #1 | `0404000a` | État binaire 0/1 ; écriture de l’ID suivi de `00 01` et 0/1 uniquement si l’état est connu ; CueMix-Bridge le nomme `HP1 MUTE` (`type: 1`) | La trace utilisateur a capturé `01` puis `00` pendant deux bascules CueMix ; l’effet des écritures depuis le programme reste à tester |
| Trim Headphones #2 | `1388000d`, `13880009` | Mapping confirmé par l’utilisateur, issu des deux ID `PHONES 2` de CueMix-Bridge ; le programme écrit les deux ID avec le même trim 0–100 | L’utilisateur confirme que les deux ID et leur écriture fonctionnent sur sa 828 ; la conversion dB reste provisoire |
| Mute Headphones #2 | `0404000c` | État binaire 0/1 ; écriture de l’ID suivi de `00 01` et 0/1 uniquement si l’état est connu | Trace utilisateur : `01` puis `00` en basculant le mute HP2 ; effet des écritures depuis le programme à tester |
| Mono/stéréo Headphones #2 | — | Aucun mapping trouvé dans la configuration CueMix 5 de CueMix-Bridge examinée ; l’interface affiche `N/A` et n’envoie aucune commande | Absence non confirmée sur le matériel |
| Faders `PHONES MIXES` | `03f801cc`, `03f80224` | CueMix-Bridge les nomme `16A-IN HEADPHONES` ; ce sont des paramètres fader haute résolution de 8 octets, pas des boutons mute | Ces entrées ne donnent pas d’identifiant mute alternatif |
| Mono/stéréo Headphones #1 | — | L’utilisateur confirme que cette sortie ne possède pas de contrôle mono ; l’interface affiche `N/A` et n’envoie aucune commande | Confirmé par l’utilisateur ; CueMix-Bridge ne mappe pas non plus de mono HP1 |

## Capturer des événements de paramètre inconnus

Lance `mise run app:launch -- trace` avec CueMix 5 ouvert pour afficher passivement toutes les trames binaires reçues en hexadécimal ; cette commande n’écrit aucun paramètre CueMix. Pour une vue filtrée, utilise `mise run app:launch -- trace --events` : chaque trame de cinq octets est affichée comme événement de paramètre candidat (`ID sur 4 octets + valeur sur 1 octet`), les ID connus sont nommés et les ID inconnus restent visibles. Les trames d’autres tailles sont masquées ; c’est une heuristique fondée sur le trafic observé, pas une spécification officielle de MOTU. Utilise `trace --raw` (ou `trace` seul) pour inspecter toutes les trames. Par exemple, deux clics sur le mute Headphones #1 ont émis `04 04 00 0a 01` et `04 04 00 0a 00` sur la 828 de l’utilisateur. Trace n’est pas un proxy transparent et ne voit pas le trafic que CueMix ne diffuse pas aux clients connectés ; si un événement recherché est absent, un proxy ou une capture sur le vrai chemin CueMix–service peut être nécessaire.

Le programme affiche `dB = -trim`. L’utilisateur a vérifié empiriquement cette correspondance pour MONITOR dans CueMix 5 ; ce n’est pas une conversion officielle publiée par MOTU. CueMix-Bridge associe deux ID de trim à chacun de `PHONES 1` et `PHONES 2`, sans documenter leur relation ni confirmer que la conversion dB MONITOR s’applique aux sorties casque ; leurs valeurs dB restent provisoires.

Les identifiants, encodages et décodages sont centralisés dans `src/protocol.rs`. Les intentions de contrôle sont définies séparément dans `src/command.rs`, sans identifiants ni octets CueMix.

## Limites et précautions

- Le WebSocket et le format binaire sont non documentés officiellement, susceptibles de changer et sans garantie de compatibilité entre versions de CueMix 5 ou modèles MOTU.
- La présence d’un service local ne signifie pas qu’il soit accessible depuis le réseau. Ne pas exposer ce WebSocket directement à Internet ou à un réseau non fiable.
- La découverte, l’authentification, les permissions, la négociation de version et une requête générale de l’état initial ne sont pas spécifiées ici.
- Les bascules mute et mono exigent un état connu ; le programme refuse de deviner. L’identifiant mute Headphones #1 `0404000a` a été capturé dans la trace de l’utilisateur ; le programme peut maintenant suivre son état et écrire cet ID, mais l’écriture depuis le programme reste à tester sur la 828.
- La section `PHONES MIXES` de CueMix-Bridge répertorie `03f801cc` et `03f80224` comme faders `16A-IN HEADPHONES`, pas comme commandes mute. Aucun autre identifiant mute HP1 n’a été trouvé dans le mapping CueMix 5 examiné.
- L’utilisateur confirme que Headphones #1 n’a pas de contrôle mono ; le programme l’indique comme indisponible au lieu de réutiliser l’identifiant mono MONITOR. Aucun mapping mono HP2 n’a été trouvé dans CueMix-Bridge ; cela ne prouve pas l’absence d’un tel contrôle sur la carte.
- L’utilisateur a confirmé les ID trim HP1 `1388000f`/`1388000b` et HP2 `1388000d`/`13880009`, ainsi que l’écriture conjointe des deux ID pour chaque sortie. Ce n’est pas une API officielle MOTU ; la conversion dB casque reste provisoire.
- Les IDs mute HP1 `0404000a` et HP2 `0404000c` ont été capturés par trace ; les écritures mute depuis l’application n’ont pas encore été testées sur la carte.
- Le support officiel du contrôle réseau via CueMix 5 ne constitue pas une garantie de support pour l’API WebSocket locale utilisée par le prototype.

## Référence communautaire

- [Mapping CueMix 5 de CueMix-Bridge](https://github.com/RadekPilich/CueMix-Bridge/blob/a8cfa1ae8bac13f0043e082a4f0f04c53dc1df3e/config/config-cuemix5.js)

## Références officielles

- [Présentation de la MOTU 828](https://motu.com/en-us/products/828/)
- [Spécifications de la MOTU 828](https://motu.com/en-us/products/828/specs/)
- [Guide de démarrage et téléchargements](https://motu.com/en-us/products/828/getting-started/)
