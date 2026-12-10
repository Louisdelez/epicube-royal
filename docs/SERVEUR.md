# Héberger une partie

Le serveur fait autorité : il simule les déplacements, valide les constructions, les tirs et les ramassages, et envoie l'état du monde aux joueurs. Il n'a pas de fenêtre et tourne aussi bien sur un ordinateur de jeu que sur une machine sans écran.

## Jouer seul : rien à faire

Quand le joueur rejoint une adresse locale (`127.0.0.1`, `localhost`) et qu'aucun serveur n'y écoute, le jeu lance lui-même `epicube-royal-server`, qui se trouve dans le même dossier que lui, sans fenêtre, sur le port du mode choisi. Il l'arrête en quittant. Un serveur déjà lancé à la main sur ce port est utilisé tel quel.

## Lancer un serveur à la main

```bash
epicube-royal-server            # Build Fight, port UDP 7777
epicube-royal-server --br       # Battle Royale, port UDP 7778
epicube-royal-server 7800       # Build Fight sur un autre port
epicube-royal-server --br 7801  # Battle Royale sur un autre port
```

Les deux modes peuvent tourner en même temps sur la même machine. Jusqu'à 8 joueurs par serveur.

## Se connecter

Dans le menu du jeu, saisir l'adresse du serveur puis choisir le mode. Le champ attend l'adresse et le port du Build Fight (`192.168.1.20:7777`) ; le bouton Battle Royale se connecte au port suivant.

On peut aussi se connecter directement, sans passer par le menu :

```bash
epicube-royal 192.168.1.20 MonPseudo
```

## Réseau local et Internet

- **Sur le même réseau** : donner aux autres joueurs l'adresse locale de la machine (`ipconfig` sous Windows, `ip a` sous Linux, Réglages > Réseau sous macOS).
- **Par Internet** : rediriger le port UDP du serveur (7777 ou 7778) sur la box vers la machine qui l'héberge, et donner son adresse publique.
- **Pare-feu** : autoriser le programme, ou ouvrir le port UDP correspondant.

Le protocole est en UDP, sans chiffrement ni compte : à réserver à des joueurs de confiance.

## Déroulement d'une partie de Battle Royale

1. Les joueurs attendent sur un îlot au large.
2. Le dirigeable traverse l'île ; on saute quand on veut, en chute libre puis en planeur.
3. Au sol : récolte, fouille des coffres, construction, combat.

La zone qui se referme et la désignation d'un dernier survivant ne sont pas encore faites.
