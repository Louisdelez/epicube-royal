# Crédits

Le code d'Epicube Royal est sous licence [MIT](LICENSE). Les ressources qu'il embarque ont leurs propres origines et licences, détaillées ici.

## Modèles 3D

Les personnages, les armes, la pioche, les objets de soin, les coffres, les munitions et les icônes de matériaux (`client/assets/*.bfm`, `client/assets/build/`) ont été créés par l'auteur du jeu avec les outils de génération [Meshy](https://www.meshy.ai) et [Tripo](https://www.tripo3d.ai) (abonnements payants), puis convertis au format du jeu par `tools/assetc`. Ils sont distribués avec le jeu sous la même licence MIT.

Tout le reste du décor (île, bâtiments, arbres, rochers, véhicules, meubles, ponts…) est dessiné par le programme lui-même : il n'y a pas de fichier de modèle pour ces éléments.

## Sons

De vrais enregistrements, tous sous licence **CC0** (domaine public), dans `client/assets/sfx/` :

| Sons | Source |
|---|---|
| Tirs (fusil d'assaut, pompe, pistolet-mitrailleur, minigun, pistolet, fusil de précision) | The Free Firearm Sound Library — Ben Jaszczak, Brian Nelson, Kevin Heras, Matthew Nanney (opengameart.org) |
| Rechargements | « Gun reload sounds » — SpringySpringo (opengameart.org) |
| Pose et destruction des pièces, pioche, pas, réception, dégâts | Kenney, « Impact Sounds » (kenney.nl) |
| Coup de pioche dans le vide, saut, coffre, caisse, changement d'arme, clic à sec | Kenney, « RPG Audio » (kenney.nl) |
| Édition, ramassage, touche, tir en pleine tête, élimination, soin, boutons | Kenney, « Interface Sounds » (kenney.nl) |

## Textures

Huit textures peintes à la main, toutes sous licence **CC0**, venues d'OpenGameArt. Le détail fichier par fichier est dans [client/assets/tex/SOURCES.md](client/assets/tex/SOURCES.md).

## Bibliothèques

Le jeu s'appuie sur des bibliothèques Rust libres, notamment [wgpu](https://wgpu.rs) (rendu), [winit](https://github.com/rust-windowing/winit) (fenêtre et entrées), [glam](https://github.com/bitshifter/glam-rs) (mathématiques), [rodio](https://github.com/RustAudio/rodio) (son), [fontdue](https://github.com/mooman219/fontdue) (texte), [serde](https://serde.rs) et [bincode](https://github.com/bincode-org/bincode) (réseau). Leurs licences figurent dans leurs dépôts respectifs.

## Mention

Epicube Royal est un projet indépendant, sans lien avec Epic Games. Son nom, sa carte, ses personnages et ses visuels sont originaux.
