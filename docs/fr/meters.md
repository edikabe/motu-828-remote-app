# Diagnostic passif des vumètres

[Accueil](README.md) · [Flux WebSocket](server.md#observer-les-niveaux-stéréo)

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
