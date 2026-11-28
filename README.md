# Epicube Royal

Jeu de tir et de construction à la troisième personne, écrit en **Rust** : on récolte, on bâtit murs, sols, rampes et cônes en une touche, on les édite, et on se bat. Deux modes : un **Build Fight** en arène et un **Battle Royale** sur une île de 2 km de côté. Le jeu tourne sur **macOS, Linux et Windows**, avec un serveur et un client séparés.

![Une rue de Port-Galet](docs/images/rue.jpg)

| | |
|---|---|
| ![L'île vue du ciel](docs/images/ile.jpg) | ![Une ville](docs/images/ville.jpg) |
| ![Le pont suspendu](docs/images/pont.jpg) | ![La centrale](docs/images/centrale.jpg) |

## Ce qu'il y a dans le jeu

- **Construction** : quatre pièces (mur, sol, rampe, cône) en bois, brique ou métal, posées sur une grille de 4 m, qui montent en solidité après la pose et s'effondrent quand plus rien ne les porte.
- **Édition** : chaque pièce se découpe case par case (fenêtre, porte, demi-mur, rampe tournée…). Un mur édité en porte reçoit un battant qui s'ouvre et se ferme.
- **Combat** : pioche, fusil d'assaut, fusil à pompe, pistolet-mitrailleur, pistolet, fusil de précision, minigun, lance-roquettes ; visée à l'épaule propre à chaque arme, bouclier, soins.
- **Déplacement** : marche, sprint avec endurance, saut, accroupi, glissade, escalade des rebords, nage, chute libre et planeur.
- **L'île** : relief calculé par formules, trois montagnes enneigées, un lac, des étangs, des rivières, six villes, quatre hameaux, des fermes, des entrepôts, une fonderie, un phare, une vieille tour, une centrale nucléaire.
- **Tout se casse** : environ 18 000 objets (arbres, rochers, voitures, meubles, clôtures, ponts…) et tous les bâtiments, pièce par pièce, donnent du bois, de la brique ou du métal.
- **Bâtiments où l'on entre** : maisons, villas, commerces, restaurants, écoles, hôtels, motels, églises, stations-service, usines, chacun avec ses portes et son aménagement.
- **Un vrai réseau routier** : routes goudronnées qui font le tour de l'île, carrefours, trois ponts (suspendu, aqueduc, pierre), chemins de terre.
- **À découvrir** : gros buissons où se cacher, feux de camp qui soignent, cheminées de la centrale qui font s'envoler, pontons, voiliers, éoliennes, puits de pétrole.
- **Réseau** : serveur qui fait autorité à 60 pas par seconde, prédiction côté client, jusqu'à 8 joueurs.

## Télécharger

Les versions prêtes à l'emploi sont sur la page [Releases](../../releases) : une archive par système, qui contient le jeu (`epicube-royal`) et le serveur (`epicube-royal-server`). Tout est dans ces deux programmes, il n'y a rien d'autre à installer que le pilote graphique.

| Système | Ce qu'il faut |
|---|---|
| Windows 10 ou 11 | une carte graphique et un pilote qui gèrent **Vulkan** (tous les pilotes récents NVIDIA, AMD et Intel) |
| Linux | Vulkan (`vulkan-tools` pour vérifier avec `vulkaninfo`), ALSA ou PipeWire pour le son |
| macOS 12 ou plus | MoltenVK et le chargeur Vulkan : `brew install molten-vk vulkan-loader` |

Le détail, système par système, est dans [docs/INSTALLATION.md](docs/INSTALLATION.md).

## Jouer

1. Lancer le serveur du mode voulu :
   - Build Fight : `epicube-royal-server` (port UDP 7777)
   - Battle Royale : `epicube-royal-server --br` (port UDP 7778)
2. Lancer le jeu : `epicube-royal`, saisir un pseudo et l'adresse du serveur (`127.0.0.1:7777` pour jouer sur sa propre machine), puis choisir le mode.

Pour jouer à plusieurs, les autres joueurs saisissent l'adresse de la machine qui fait tourner le serveur. Voir [docs/SERVEUR.md](docs/SERVEUR.md).

### Touches par défaut

Les touches sont repérées par leur position sur le clavier : la disposition est la même en AZERTY et en QWERTY (la touche notée `W` ici est `Z` sur un clavier français). Toutes se changent dans Paramètres.

| Action | Touche | Action | Touche |
|---|---|---|---|
| Avancer, reculer, gauche, droite | `W` `S` `A` `D` | Mur, sol, rampe, cône | `Q` `F` `C` `V` |
| Sauter | `Espace` | Éditer une pièce | `G` |
| Sprinter | `Maj gauche` | Changer de matériau | clic droit en construction |
| S'accroupir, glisser | `Ctrl gauche` | Pioche, emplacements 1 à 5 | `1` à `6` |
| Tirer, poser | clic gauche | Recharger | `R` |
| Viser | clic droit | Ramasser, ouvrir une porte, un coffre, allumer un feu | `E` |
| Inventaire | `Tab` | Lâcher l'objet | `X` |
| Carte | `M` | Menu | `Échap` |

Le guide complet est dans [docs/JOUER.md](docs/JOUER.md).

## Compiler depuis les sources

Il faut [Rust](https://rustup.rs) (édition 2021, version stable récente).

```bash
git clone https://github.com/Louisdelez/epicube-royal.git
cd epicube-royal
cargo build --release
```

Les deux programmes sont alors dans `target/release/`. Sous Linux, installer d'abord les en-têtes du son et de l'affichage (voir [docs/INSTALLATION.md](docs/INSTALLATION.md)).

```bash
cargo run --release -p server -- --br     # le serveur du Battle Royale
cargo run --release -p client             # le jeu
cargo test                                # les tests
```

## Documentation

| Document | Contenu |
|---|---|
| [docs/INSTALLATION.md](docs/INSTALLATION.md) | prérequis et compilation pour macOS, Linux et Windows |
| [docs/JOUER.md](docs/JOUER.md) | modes de jeu, commandes, construction, édition, armes, île |
| [docs/SERVEUR.md](docs/SERVEUR.md) | héberger une partie, ports, options |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | organisation du code, réseau, rendu, génération de l'île, tests |
| [docs/JOURNAL.md](docs/JOURNAL.md) | notes de conception détaillées, système par système |
| [CREDITS.md](CREDITS.md) | origine et licence des sons, textures et modèles |

## Licence

Le code est sous licence [MIT](LICENSE). Les sons, textures et modèles ont leurs propres licences, détaillées dans [CREDITS.md](CREDITS.md).

Epicube Royal est un projet indépendant. Il n'est ni affilié à Epic Games ni approuvé par cette société ; son nom, sa carte, ses personnages et ses visuels sont originaux.
