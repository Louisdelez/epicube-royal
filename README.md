# Epicube Royal

Jeu de tir et de construction à la troisième personne, écrit en **Rust** : on récolte, on bâtit murs, sols, rampes et cônes en une touche, on les édite, et on se bat. Deux modes : un **Build Fight** en arène et un **Battle Royale** sur une île de 2 km de côté. Le jeu tourne sur **macOS, Linux et Windows**, avec un serveur et un client séparés.

![Une rue de Port-Galet](docs/images/rue.jpg)

| | |
|---|---|
| ![L'île vue du ciel](docs/images/ile.jpg) | ![Une ville](docs/images/ville.jpg) |
| ![Le pont suspendu](docs/images/pont.jpg) | ![La centrale](docs/images/centrale.jpg) |
| ![Le choix du personnage](docs/images/personnage.jpg) | ![Le menu](docs/images/menu.jpg) |

## Ce qu'il y a dans le jeu

- **Cinq personnages au choix** : Skyfox Maverick, Urban Trailblazer, Orange Vanguard, Violet Velocity et Trailblazer Maya, à choisir dans Paramètres > Personnage ; les autres joueurs voient celui qu'on a choisi.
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

### Avec Epicube Hub (le plus simple)

Epicube Royal est disponible dans [Epicube Hub](https://epicube.ch), le lanceur des jeux Epicube : il l'installe, le lance et le met à jour tout seul à chaque nouvelle version. Le lanceur se télécharge sur la page de [ses releases](https://github.com/Louisdelez/epicube-hub/releases/latest).

### Archives

Les versions prêtes à l'emploi sont aussi sur la page [Releases](../../releases) : une archive par système, qui contient le jeu (`epicube-royal`) et le serveur (`epicube-royal-server`).

| Système | Archive | Ce qu'il faut |
|---|---|---|
| Windows 10 ou 11 | `windows-x86_64.zip` | un pilote graphique qui gère **Vulkan** (tous les pilotes récents NVIDIA, AMD et Intel) |
| Linux | `linux-x86_64.tar.gz` | Vulkan, et ALSA ou PipeWire pour le son |
| macOS 12 ou plus, puce Apple | `macos-arm64.tar.gz` | rien : Vulkan si MoltenVK est installé, sinon Metal |
| macOS 12 ou plus, Intel | `macos-x86_64.tar.gz` | idem |

Le détail, système par système, est dans [docs/INSTALLATION.md](docs/INSTALLATION.md).

## Jouer

**Seul ou sur sa propre machine** : lancer `epicube-royal`, saisir un pseudo et laisser l'adresse `127.0.0.1:7777`, puis choisir **Build Fight** ou **Battle Royale**. Le jeu démarre lui-même le serveur qu'il lui faut, sans fenêtre, et l'arrête en quittant.

**À plusieurs** : un joueur lance le serveur (`epicube-royal-server`, ou `epicube-royal-server --br` pour le Battle Royale), les autres saisissent l'adresse de sa machine. Voir [docs/SERVEUR.md](docs/SERVEUR.md).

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
| [CHANGELOG.md](CHANGELOG.md) | ce qui change d'une version à l'autre |
| [CREDITS.md](CREDITS.md) | origine et licence des sons, textures et modèles |

## Licence

Le code est sous licence [MIT](LICENSE). Les sons, textures et modèles ont leurs propres licences, détaillées dans [CREDITS.md](CREDITS.md).

Epicube Royal est un projet indépendant. Il n'est ni affilié à Epic Games ni approuvé par cette société ; son nom, sa carte, ses personnages et ses visuels sont originaux.
