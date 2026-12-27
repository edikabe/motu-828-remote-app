# 828 Remote — MOTU 828 (2024)

**Langues :** [English](../../README.md) · Français · [Español](../es/README.md) · [Deutsch](../de/README.md)

828 Remote pilote les huit sorties de la MOTU 828 (2024) via CueMix 5. Elle fonctionne selon deux modes :

- **Mode client** (`cargo run`) : une interface dans le terminal qui dialogue directement avec CueMix 5.
- **Mode serveur** (`cargo run -- serve`) : un serveur local REST et WebSocket qui permet à d’autres programmes, comme le [contrôleur 3D](https://github.com/edikabe/motu-828-physical-remote), d’envoyer des commandes et de recevoir les changements.

<p align="center">
  <img src="../terminal.webp" width="680" alt="828 Remote dans le terminal : PHONES #2 à −18 dB, vumètres stéréo actifs, MUTE désactivé">
</p>

## Démarrage rapide

Avec Rust installé, ouvrez CueMix 5. À la racine du dépôt, remplacez le numéro fictif par celui de votre 828.

```sh
export MOTU_SERIAL=828E0000XX
cargo run
```

Commencez à faible volume, casques retirés. **← →** changent de sortie, **↑ ↓** règlent le volume, **M** coupe le son et **O** active le mono sur MONITORING. **− / +** règlent le plafond du vumètre sans modifier le son.

## Le rôle de 828 Remote

Pour connecter le [contrôleur 3D local](https://github.com/edikabe/motu-828-physical-remote), lancez plutôt `cargo run -- serve`. Le serveur sans authentification doit rester sur `127.0.0.1:8280`. [Démarrage automatique avec launchd sur macOS](server.md#launchd).

Sur un Stream Deck 15 touches, installez [MOTU 828 Studio](https://github.com/edikabe/motu-828-streamdeck-remote). Le plugin se connecte directement au serveur local. [Notes de version (EN)](../../CHANGELOG.md).

```mermaid
flowchart LR
    ui["Contrôleur 3D local"] <--> relay["Relais Node.js"]
    relay <-->|WebSocket| api
    clients["Clients API locaux"] <-->|REST / WebSocket| api
    subgraph remote["828 Remote · Rust"]
        tui["Terminal"]
        api["serve"]
    end
    tui <--> cue["CueMix 5"]
    api <--> cue
    cue <--> motu["MOTU 828"]
```

## Ce qu’il reste à faire

- Décoder les vumètres de MAIN OUT 1–2 et des quatre paires LINE OUT de 3–4 à 9–10. Seuls MONITORING et les deux casques fournissent des niveaux. Une mesure absente ne signifie pas que la sortie est silencieuse.
- Étalonner MONITORING et PHONES #1 comme PHONES #2. Vérifier sur la carte l’effet de MUTE sur les paires 1–2, 5–6, 7–8 et 9–10.

## Documentation

- [Commandes et diagnostic](guide.md) · [Serveur et API](server.md) · [Diagnostic des vumètres](meters.md)
- [Architecture et responsabilités des composants](architecture.md)
- [Protocole de communication avec CueMix 5](cuemix-protocol.md)
- [Notes sur le protocole réseau](network-protocol.md)
- [Issues du projet](https://github.com/edikabe/motu-828-remote-app/issues)

Un grand merci au projet communautaire [CueMix-Bridge](https://github.com/RadekPilich/CueMix-Bridge), dont l’analyse du code a fourni des informations précieuses sur le protocole CueMix et le format des messages. CueMix-Bridge est un projet non officiel et MOTU ne documente ni ne garantit ce protocole. Voir les [notes sur le protocole CueMix 5](cuemix-protocol.md) pour les détails techniques et les limites.
