# Journal technique

Notes de conception accumulées au fil du développement : chaque section décrit un système du jeu, les choix faits et les mesures relevées. Les sections les plus anciennes peuvent décrire un état dépassé par les suivantes ; pour une vue d'ensemble à jour, voir [ARCHITECTURE.md](ARCHITECTURE.md).

Jeu de build fight original en Rust : rendu **wgpu sur le backend Vulkan** (MoltenVK sur macOS), serveur autoritaire et client séparés.

## Lancer

Dans un premier terminal, le serveur :

```bash
cargo run --release -p server
```

Dans un autre terminal, un client (un par joueur) :

```bash
cargo run --release -p client
```

Pour rejoindre un serveur sur une autre machine du réseau : `cargo run --release -p client -- 192.168.1.20 MonPseudo`
(port UDP 7777 par défaut ; `cargo run --release -p server -- 7778` pour en changer).

Vulkan est obligatoire : sur macOS il faut MoltenVK et le chargeur Vulkan (`brew install molten-vk vulkan-loader`).
Le titre de la fenêtre et le coin haut-gauche affichent le backend et la carte graphique utilisés.

## Deux modes de jeu

| Mode | Carte | Serveur |
|---|---|---|
| Build Fight | l'arène plate de 80 m | `./target/release/epicube-royal-server` (port 7777) |
| Battle Royale | une île de 2 km de côté | `./target/release/epicube-royal-server --br` (port 7778) |

Le menu principal propose les deux boutons ; le client se connecte au port du Build Fight, ou au suivant pour le Battle Royale.

### L'île (première étape du Battle Royale)

Carte originale, calculée par formules dans `shared/src/terrain.rs` (la même côté serveur et côté client) :
relief en collines avec cinq hauteurs marquées, un lac, deux rivières jusqu'à la mer, un marais, une forêt,
et 11 lieux bâtis (villes, fermes, entrepôts, fonderie, refuge) sur des terrains aplanis.

- 46 bâtiments faits de pièces ordinaires (environ 750) : destructibles et éditables comme celles des joueurs.
- Un coffre et un objet au sol par bâtiment, une caisse de munitions dans un sur trois.
- Arbres avec collision, mer où l'on a pied jusqu'à 90 cm, ciel de jour.
- Marche, saut, construction, tirs et effondrement suivent le relief.
- Seules les pièces à moins de 380 m ont un maillage ; les ombres suivent le joueur.

Pas encore fait : arrivée par les airs, zone qui se referme, récolte des matériaux, plus de 8 joueurs.

## Menus et interface

- Le jeu s'ouvre sur un **menu principal** : pseudo, adresse du serveur, Jouer, Paramètres, Quitter.
  Avec une adresse en argument (`client 192.168.1.20 MonPseudo`), il se connecte directement.
- **Échap** en partie ouvre le menu pause (Reprendre, Paramètres, Menu principal, Quitter).
- **Paramètres** : sensibilité, champ de vision, inversion de l'axe vertical, affichage FPS/ping, plein écran,
  et réassignation de toutes les touches. Tout est enregistré dans `~/.config/epicube-royal/settings.cfg`.
- **Tab** (maintenu) : tableau des scores avec pseudos, éliminations, morts, ratio et ping.
- En jeu : boussole en haut au milieu, minimap en haut à droite, pseudos au-dessus des joueurs,
  vie de la pièce visée, chiffres de dégâts et bannière d'élimination.

## Touches

Touches par défaut, modifiables dans Paramètres. Elles sont lues par position physique : le tableau donne les lettres d'un clavier AZERTY.

| Action | Touche |
|---|---|
| Se déplacer | Z Q S D |
| Sauter / sprinter | Espace / Maj gauche |
| Viser | Souris |
| Tirer, ou poser la pièce (maintenir pour enchaîner) | Clic gauche |
| Pioche | 1 |
| Les cinq cases d'inventaire | 2 à 6 |
| Ramasser l'objet au sol le plus proche | E |
| Lâcher l'objet tenu | X |
| Viser (zoom, tir plus précis ; lunette au sniper) | Clic droit maintenu, avec une arme |
| Changer d'objet | Molette, hors construction |
| Mur / sol / rampe / cône | A / F / C / V |
| Changer de matériau (bois, brique, métal) | Clic droit ou molette |
| Éditer la pièce visée | G, clic gauche, G pour valider |
| Remettre la pièce entière (en édition) | Clic droit |
| Recharger | R |
| Tableau des scores | Tab |
| Menu pause | Échap |

## Butin, armes et soins

On apparaît avec la pioche seule. Les onze objets sont posés au sol au pied du V central, en deux rangées (une par
camp) : on s'approche et on appuie sur la touche Ramasser. L'inventaire a **cinq cases** en plus de la pioche ; s'il est plein, l'objet tenu en
main est échangé contre celui du sol. Un objet ramassé réapparaît à sa place après 15 s. Quand un joueur est éliminé,
tout son inventaire tombe au sol.

| Arme | Dégâts | Cadence | Chargeur | Particularité |
|---|---|---|---|---|
| Pioche | 20 (75 sur les constructions) | 2,5/s | — | Corps à corps |
| Fusil d'assaut | 30 | 5,5/s | 30 | Polyvalent, tête ×1,5 |
| Fusil à pompe | 9 × 11 | 1/s | 5 | Dévastateur de près, faible de loin |
| PM | 16 | 12/s | 30 | Courte portée |
| Minigun | 17 (32 sur les constructions) | 13/s | sans | Doit se lancer 0,7 s avant de tirer |
| Lance-roquettes | 110 (300 sur les constructions) | — | 1 | Explosion de 5 m, blesse aussi le tireur |
| Pistolet | 24 | 6,5/s | 16 | Précis, tête ×2 |
| Fusil de sniper | 110 | 1 tir puis rechargement | 1 | Tête ×2,5 ; parfaitement précis dans la lunette, imprécis sans |

Les dégâts des armes à feu baissent avec la distance (sauf sniper et roquettes). La réserve de munitions est illimitée, seul le chargeur compte.

| Soin | Effet | Plafond | Durée | Pile |
|---|---|---|---|---|
| Bandages | +15 vie | 75 | 3,5 s | 15 |
| Kit de soin | vie à 100 | 100 | 10 s | 3 |
| Mini potion | +25 bouclier | 50 | 2 s | 6 |
| Grosse potion | +50 bouclier | 100 | 5 s | 3 |

Un soin s'utilise en gardant le clic enfoncé ; relâcher ou changer d'objet annule. Une pile vide libère sa case.

## Règles

- Grille aux proportions de Fortnite (512 de large pour 384 de haut) : une case fait 4 m de large pour 3 m de haut.
  Un escalier monte donc de 3 pour 4, soit **36,87°** ; la pyramide et les cônes édités ont la même pente.
- Une pièce doit toucher le sol ou une autre pièce par au moins une arête ; une structure qui n'est plus reliée au sol s'effondre.
- Bois 150 PV, brique 300 PV, métal 500 PV. Une pièce posée démarre fragile et se renforce (4 s, 11 s, 24 s).
- Édition (G) : la pièce se transforme selon ce qu'on choisit, et une forme impossible s'affiche en rouge.
  - Mur (3×3) : fenêtre, porte, arche, demi-mur, muret, colonne ; trois cases en L dans un coin donnent un mur en triangle.
  - Sol (2×2) : trou, demi-sol, quart de sol.
  - Rampe : on trace la montée en glissant sur une grille 3×3. Une ligne au milieu change le sens, une ligne sur un bord
    donne une demi-rampe, un coude un escalier en angle, un demi-tour un escalier tournant.
  - Cône (2×2) : chaque case relève un coin — plan incliné, toit à deux pans, formes en pointe.
- 100 PV + 100 de bouclier, réapparition après 3 s, 999 de chaque matériau.
- Carte : dalle de métal sombre de 80 m flottant dans l'espace. Au centre, deux rampes fixes indestructibles en V
  (bas joints, une qui monte de chaque côté), avec le butin posé au sol à leur pied. Les deux camps apparaissent face
  au V, à l'ouest et à l'est. À droite de chaque point d'apparition, une **borne à bouton rouge** : la touche Ramasser
  y efface toutes les constructions.

## Style

Dalle de métal clouté dans l'espace, ciel étoilé avec nébuleuse, rampes noires à liseré néon, ombres portées.
Les pièces se matérialisent depuis un plan bleu translucide à la pose et se fissurent quand elles sont abîmées.
Le personnage est un modèle articulé original généré dans le code (`client/src/character.rs`) et animé par programme :
course, saut, visée, tir, coup de pioche, mode construction. L'interface utilise une police condensée du système
(Impact sur macOS), avec une police de secours intégrée.

## Performances

Le jeu vise 240 images par seconde. Réglages dans Paramètres :

- **Limite d'images par seconde** (30 à 360, ou illimité ; 240 par défaut) et **synchro verticale** (désactivée par défaut).
- **Échelle de rendu** (50 à 100 %) : la scène est dessinée à une fraction de la résolution de l'écran, l'interface
  restant nette.
- **Échelle automatique** (activée par défaut) : si la limite d'images n'est pas tenue, l'échelle de rendu baisse
  d'elle-même, puis remonte dès qu'il y a de la marge. Elle ne baisse pas quand cela n'apporterait rien.
- **Ombres** activables.

En fenêtre, macOS plafonne la présentation (130 à 210 images/s mesurées sur un écran 60 Hz, de façon irrégulière) :
pour 240 images/s stables, passer en plein écran.

Mesures sur un MacBook Pro 16" (Radeon Pro 5500M), plein écran 3072×1920, scène de 350 constructions (1,4 million de
sommets), ombres activées, sans limite d'images :

| Échelle de rendu | Au départ | Après optimisation |
|---|---|---|
| 100 % | environ 60 | 220 à 235 |
| 60 % | — | 320 à 345 |

Avec la limite à 240 et l'échelle automatique, cette scène tient 240 images/s à 100 %.

Ce qui rend cela possible :

- personnages et objets animés par la carte graphique : seules leurs matrices sont envoyées ;
- ombres du décor recalculées seulement quand il change ;
- mise à jour d'une seule pièce à la fois dans le tampon du décor ;
- pré-passe de profondeur : chaque pixel n'est calculé qu'une fois, même derrière dix constructions ;
- faces arrière ignorées par la carte graphique ;
- fond du ciel précalculé dans une texture, texte à contour en un seul rectangle par lettre ;
- compilation optimisée d'un bloc (LTO, une seule unité, processeur de la machine).

Essais écartés, mesures à l'appui : **Metal natif** est ici plus lent que Vulkan via MoltenVK (environ 100 images/s,
plafonné) ; il reste disponible avec `metal=true` dans le fichier de réglages. Réécrire des parties en C, Zig ou
assembleur n'apporterait rien : le code Rust n'occupe que 0,3 ms par image.

Le binaire est compilé pour le processeur de cette machine (`.cargo/config.toml`) : retirer ce réglage avant de le
copier sur un autre ordinateur.

Banc d'essai (serveur lancé) : `BF_BENCH=10 BF_DEMO=/tmp/bench BF_SCRIPT=bench cargo run --release -p client -- 127.0.0.1`.
`BF_PROF=1` affiche les mêmes mesures pendant une partie normale.

## Organisation

- `shared/` — grille, pièces, physique, lancers de rayon, protocole réseau (utilisé par les deux côtés).
- `server/` — simulation autoritaire à 60 Hz, UDP, validation des poses, éditions et tirs.
- `client/` — fenêtre winit, rendu wgpu/Vulkan, prédiction du déplacement, interface.
- `tools/assetc/` — conversion des modèles 3D (compilé seulement sur demande).

## Sons

De vrais enregistrements, tous en licence CC0 (domaine public), rangés dans `client/assets/sfx/` et intégrés au programme :

| Sons | Source |
|---|---|
| Tirs (fusil d'assaut, pompe, PM, minigun, pistolet, sniper) | The Free Firearm Sound Library — Ben Jaszczak, Brian Nelson, Kevin Heras, Matthew Nanney (opengameart.org) |
| Rechargements | « Gun reload sounds » — SpringySpringo (opengameart.org) |
| Pose et destruction des pièces, pioche, pas, réception, dégâts | Kenney, « Impact Sounds » (kenney.nl) |
| Coup de pioche dans le vide, saut, coffre, caisse, changement d'arme, clic à sec | Kenney, « RPG Audio » |
| Édition, ramassage, touche, tir en pleine tête, élimination, soin, boutons | Kenney, « Interface Sounds » |

L'explosion est un tir de fusil de chasse ralenti (ces banques n'ont pas d'explosion) et le départ de roquette est
synthétisé. Plusieurs enregistrements alternent pour les pas, les impacts et les poses. Les sons du monde sont atténués
avec la distance et placés à gauche ou à droite. Le volume se règle dans les paramètres, onglet « Build et son ».

Pour changer un son : modifier la liste de `tools/sfx/sfx.py` puis le relancer
(`python3 tools/sfx/sfx.py <dossier des banques> client/assets/sfx client/src/sfx_files.rs`).

## Réglages de construction

Onglet « Construction » des paramètres, repris des réglages de Fortnite :

| Réglage | Effet | Par défaut |
|---|---|---|
| Confirmer l'édition au relâchement | relâcher le clic valide l'édition ; le clic droit remet la pièce entière et valide | oui |
| Construction turbo | clic maintenu : les pièces se posent à la chaîne | oui |
| Changement de matériau automatique | passe au matériau suivant quand celui en main est épuisé | oui |
| Édition simple | la touche d'édition retire directement la case visée d'un mur ou d'un sol | non |

## Visée et tir

Sources : documentation UEFN d'Epic (caméra orbitale), code source de Lyra (le jeu de tir d'exemple d'Epic,
`LyraGameplayAbility_RangedWeapon`), et l'étude TPS-Study qui reconstitue le tir de Fortnite.

- Caméra à l'épaule droite : 50 cm sur le côté, à hauteur des yeux, champ de vision de 80° à l'horizontale (valeurs
  par défaut d'Epic). Distance : 3,35 m, et 1,8 m en visée (mesurées sur des captures de Fortnite, Epic ne les publie pas).
- Le tir part du point de la ligne de visée de la caméra le plus proche du personnage, dans la direction exacte de la
  caméra (règle de Lyra). Si un obstacle se trouve à moins de 1,5 m devant le canon, le tir part du canon et le touche.
- La dispersion est un cône autour de cette direction, deux fois plus serré en visée.
- L'arme est tenue à l'épaule droite et sa ligne de visée est tournée vers le point que vise le réticule.
- Viser (clic droit) rapproche la caméra, resserre le champ de vision d'un sixième et divise la vitesse par deux.

## Modèles 3D

Les personnages, les armes, la pioche et les objets de soin sont des modèles texturés, rangés dans `client/assets/*.bfm`
et intégrés au programme à la compilation. Ils viennent de fichiers GLB beaucoup trop lourds pour le jeu
(428 Mo en tout, jusqu'à 1,6 million de triangles pour un seul objet) ; l'outil `tools/assetc` les convertit :

| | Avant | Après |
|---|---|---|
| Armes et objets (12) | 300 000 à 1 600 000 triangles, 3 textures de 2 à 5 Mo | 3 000 à 8 000 triangles, 1 texture 512² |
| Personnages (5) | 10 400 triangles, 3 textures de 2 à 5 Mo | maillage inchangé, 1 texture 1024², squelette + marche et course |
| Taille totale | 428 Mo | 21 Mo |

Seule la texture de couleur est gardée (pas de relief ni de métal : le rendu est de style dessin animé).
Les jambes et le buste suivent les animations de marche et de course ; les bras sont placés sur l'objet tenu par le programme.
Chaque joueur choisit l'un des cinq personnages dans Paramètres > Personnage ; le choix passe par le serveur (message `Hello`, action `Character`, liste `Roster`).

### Coffres, munitions et icônes

`client/assets/x_*.bfm` : coffre et caisse de munitions (ouverts et fermés), cinq types de munitions, et les trois
matériaux (rondins, brique, poutrelle). Toutes les icônes du HUD sont dessinées au lancement à partir des vrais
modèles : objets de l'inventaire, matériaux, type de munition de l'arme tenue, et les quatre pièces de construction
dans le matériau choisi.

Règles (touche Ramasser, à moins de 3 m) :

| | Effet | Se regarnit en |
|---|---|---|
| Coffre (2 sur la carte) | lâche deux armes différentes et un soin devant lui | 30 s |
| Caisse de munitions (2) | ajoute à la réserve : 60 légères, 60 moyennes, 6 lourdes, 10 cartouches, 2 roquettes | 20 s |

Les armes puisent maintenant dans une réserve par type de munitions (légères : PM et pistolet ; moyennes : fusil
d'assaut ; lourdes : sniper ; cartouches : pompe ; roquettes). Une arme prise sur la carte ou dans un coffre vient
avec deux chargeurs de réserve ; une arme lâchée puis reprise n'en redonne pas. La réserve est perdue à la mort.
Le minigun n'a pas de chargeur et ne consomme pas de réserve. Coffres et caisses n'ont pas de collision.

### Éléments de construction

Les murs, sols, escaliers et cônes sont assemblés à partir de 36 éléments rangés dans `client/assets/build/` :
branches et planches (bois), briques, tôles, panneaux, barres (métal).

- Briques, tôles, planches et fines branches : l'objet d'origine (jusqu'à 780 000 triangles) est remplacé par un bloc
  de 12 triangles dont les six faces portent une vue de l'objet ; son contour est découpé par la transparence de la texture.
- Grosses branches du cadre et des diagonales : maillage simplifié à 110–200 triangles.
- Bois : cadre de grosses branches, une trentaine de fines branches serrées, une diagonale de chaque côté, des cordes.
- Brique : 14 rangées de petites briques de trois tons, certaines manquantes.
- Métal : tôles et panneaux qui se chevauchent, peints de cinq coloris.
- Sur la scène de test (350 pièces), le décor passe de 1,35 à 1,13 million de sommets.

`BF_NOKIT=1` relance le jeu avec les anciennes constructions (comparaison) ; `BF_HEADLESS=1` produit les captures
de démonstration sans rien afficher à l'écran.

Pour reconvertir après avoir changé un modèle (orientation, taille et prise en main se règlent dans `tools/assetc/src/props.rs`) :

```bash
cargo run --release -p assetc -- <dossier des .glb> client/assets
```

## Tests

```bash
cargo test
```

`shared` teste les règles de pose, l'effondrement, les collisions et les tirs ; `server/tests/bot.rs` lance un vrai serveur UDP
et deux clients automatiques (déplacement, construction, édition, tirs, élimination, réapparition).

Démonstration automatique avec captures d'écran (serveur lancé) : `BF_DEMO=captures cargo run -p client`.

## Battle Royale : attente et traversée

En mode Battle Royale (`server --br`), la partie se déroule en trois temps :

1. **Îlot d'attente** — tout le monde apparaît sur un petit îlot au large, sans dégâts, pendant 20 s.
2. **Traversée** — un dirigeable survole l'île en ligne droite (cap tiré au hasard) à 190 m d'altitude.
   `Espace` pour sauter ; au bout du trajet tout le monde est largué.
3. **Descente** — chute libre dirigeable au regard, puis planeur qui s'ouvre tout seul à 42 m du sol.

## Battle Royale : décor cassable et récolte

Sur l'île, tout se casse, et la pioche récolte le matériau de ce qu'elle frappe (on commence à 0, plafond 999) :

| Objet | Donne | Points de vie |
|---|---|---|
| Sapins, feuillus, bouleaux, buissons, caisses, clôtures, meules de foin | bois | 40 à 450 |
| Rochers et gros blocs | brique | 300 à 700 |
| Voitures, barils, lampadaires, conteneurs | métal | 120 à 900 |
| Murs, planchers et toits des bâtiments | leur matériau | 150 à 500 |

- **Bâtiments** : maisons en brique ou en bardage, granges, hangars en tôle, usine, chalets, boutiques. Chacun est fait de
  morceaux (murs à fenêtres et portes encadrées, planchers, escaliers, toit à deux pentes avec pignons) qui se cassent un par
  un ; un morceau qui n'est plus porté s'effondre. Ils ne s'éditent pas.
- **Sol** : herbe, roche sur les pentes, sable des rives et chemins de terre entre les lieux, dessinés par le shader.
- Le décor est le même pour tout le monde (`shared/src/props.rs`) ; le serveur ne transmet que ce qui a été abîmé ou détruit.
- `BF_NOLOBBY=1` sur le serveur saute l'attente et la traversée (essais).

## Déplacements et animations

| Action | Touche | Règle |
|---|---|---|
| S'accroupir | `Ctrl gauche` (réglable) | 3,2 m/s, cible plus basse pour les tirs (1,25 m) |
| Glisser | `Ctrl` en plein sprint | part à 11,5 m/s et ralentit pendant 0,95 s ; un saut l'interrompt |
| Grimper | sauter contre un rebord en avançant | rebord de 0,75 à 2,4 m au-dessus des pieds, avec une surface où se tenir derrière (plancher, rocher, voiture, conteneur…) ; un mur seul ne s'enjambe pas |
| Nager | automatique en eau profonde (île) | 4 m/s, 5,4 en sprint, pas de saut |

Chaque état a sa posture, calculée sur le squelette (jambes et bras par cinématique inverse) : accroupi, glissade,
saut (impulsion puis détente), réception amortie, chute libre, planeur, nage, escalade en deux temps. En marchant de
côté ou en reculant, le bassin se tourne vers la direction de marche pendant que le buste reste sur la visée.
Scénario de capture : `BF_SCRIPT=anims`.

## Performances

- Seul ce qui est dans le champ de la caméra est dessiné (pièces, zones de décor, zones de relief de 128 m), le proche
  d'abord pour qu'il cache le reste ; les ombres ne viennent que de ce qui entoure le joueur.
- Le recalcul du décor en se déplaçant est étalé : quelques millisecondes par image au plus, sauf ce qui se construit ou
  se trouve à moins de 40 m, qui n'attend jamais.
- Mesures : `BF_BENCH=<secondes>` affiche les temps par image ; avec `BF_HEADLESS=1 BF_GPUWAIT=1`, le temps de la carte
  graphique est compté sans plafond d'affichage. `BF_NOCULL=1` désactive le tri par le champ de vision (comparaison).

## Réglages tirés d'une vidéo de référence (non distribuée)

- **Visée** : caméra à 0,95 m derrière l'épaule (tête ≈ 37 % de la hauteur d'écran), transition d'un tiers de seconde,
  arme à l'épaule sous la ligne du regard.
- **Tir** : flamme orangée à la bouche du canon, douilles éjectées, chiffres de dégâts bleus quand le bouclier encaisse.
- **Sprint** : la caméra recule de 0,55 m, le corps se penche, l'arme à feu est rangée et les bras balancent ; une jauge
  d'énergie se vide en 10 s de sprint et se recharge en 5 s (à sec, il faut en retrouver un quart pour repartir).

## Une visée par arme (clic droit)

| Armes | Style | Caméra | Arme |
|---|---|---|---|
| Fusil d'assaut, mitraillette, pistolet | Fortnite récent | à 0,95 m, à hauteur des yeux | viseurs à la hauteur du réticule, tournée vers lui |
| Fusil à pompe, minigun, lance-roquettes | Fortnite Chapitre 1 | à 1,70 m, 28 cm au-dessus des yeux | sous le réticule, pointe vers lui |
| Sniper | lunette | — | — |

Réglage dans `client/src/character.rs` (`ads_style`). La hauteur de caméra est envoyée avec chaque tir pour que le
serveur fasse partir le tir exactement du réticule.

## Système de carte (inspiré de la partition du monde d'Unreal / UEFN)

Fortnite découpe son île en cellules chargées selon la distance au joueur, remplace les cellules lointaines par des
versions simplifiées d'un seul bloc (HLOD) et garde le relief toujours chargé mais de moins en moins fin. Ici :

| Élément | Cellule | En détail jusqu'à | Au-delà |
|---|---|---|---|
| Relief | zones de 128 m | 380 m | un point sur 2, puis sur 4 après 800 m (jupes sous les bords, pas de jour) |
| Bâtiments | un par bâtiment | 230 m | un bloc simplifié aux couleurs du bâtiment, visible de toute l'île |
| Décor (arbres, rochers…) | zones de 64 m | 270 m | formes simplifiées, petits objets masqués |
| Pièces des joueurs | une par pièce | 380 m | non dessinées |

- **Grille spatiale** (`shared`) : un tir avance de cellule en cellule au lieu de passer toutes les pièces en revue ;
  l'effondrement ne vérifie que ce qui touchait la pièce détruite ; une explosion ne regarde que les cellules voisines.
- **Pertinence réseau** : les tirs et les coups sur le décor ne sont envoyés qu'aux joueurs à portée (450 m / 300 m).
- `BF_BENCH` affiche l'état des portées (zones de relief par finesse, bâtiments en détail).

## Style visuel de l'île

- **Lumière** : passage ombre-lumière resserré, soleil chaud, ombres bleu-violet jamais grises, couleurs saturées.
- **Ciel** : dégradé bleu soutenu et gros nuages blancs qui dérivent. **Eau** : turquoise, vaguelettes, écume au rivage.
- **Villes** : une rue nord-sud et une est-ouest goudronnées (ligne jaune, bandes blanches, bordures), trottoirs en
  dalles, lampadaires, voitures garées, barils au carrefour. Les bâtiments sont placés hors des rues.
- **Maisons** : volets, auvent au-dessus des portes, cheminées de brique.
- **Herbe** : touffes en relief dans un rayon d'environ 100 m autour du joueur (pas sur les chemins, rues et plages).

## Intérieurs des bâtiments

- **Sol et murs** : parquet au rez-de-chaussée (un morceau cassable par cellule), murs intérieurs enduits et peints avec
  plinthe ; les granges gardent leurs planches, les hangars et chalets leur matière.
- **Mobilier cassable** (bois ou métal à la pioche) : canapé, table et chaises, bibliothèque, réfrigérateur ; lit,
  armoire et chaise à l'étage ; rayonnages dans les hangars et l'usine ; foin et caisses dans les granges.
- **Caméra** : elle ne se loge plus dans un linteau ou un montant quand on se tient dans l'axe d'une porte.
- `BF_SPAWN="x,z"` sur le serveur fait apparaître à un endroit précis (essais) ; scénario de capture `BF_SCRIPT=maison`.

## Stabilité sur la durée

- Le tampon du décor réutilise maintenant le plus petit trou libre qui convient, fusionne les trous voisins et se
  raccourcit quand sa fin se libère. Avant, il grossissait sans fin en se déplaçant (343 000 sommets au départ,
  2,2 millions après trois minutes de partie).
- Vu du ciel (dirigeable, chute libre), le décor passe en version simplifiée ; à bord du dirigeable, la position du
  joueur est calculée en continu côté client.
- Mesures longues : `BF_SCRIPT=tour` (sprint en boucle, `BF_TOUR` = images entre deux changements de cap) avec
  `BF_BENCH` ; `BF_PROF=1` sur le serveur affiche sa cadence, son pire pas et ses files d'attente toutes les 5 s.

## Cartes

- **Mini-carte** (île) : les 440 m autour du joueur, nord en haut, joueur au centre. Relief ombré, plages, forêts,
  chemins, rues, arbres et toits des bâtiments ; nom du lieu ; trajet et position du dirigeable pendant la traversée.
- **Écran carte** : touche `M` (réglable), `M` ou `Échap` pour fermer. Les scores dans un bandeau à gauche, la carte en
  grand à droite : toute l'île, noms des lieux, quadrillage A-H / 1-8 (dans l'arène, la plateforme et les constructions).
- **Inventaire** : touche `Tab`, panneau à droite : ressources, munitions par type, objet tenu avec ses caractéristiques,
  les six cases. `Tab` ou `Échap` pour fermer.
- **Curseur libre** dans ces deux écrans. Inventaire : clic sur une case pour la prendre en main, clic droit pour
  lâcher son contenu. Carte : clic pour poser un repère (losange jaune sur les cartes, colonne de lumière dans le
  monde), clic droit pour l'effacer.
- **Zoom de la carte** : molette (ou défilement au pavé tactile) jusqu'à × 8, centré sur le curseur ; glisser avec le
  bouton gauche pour déplacer la vue. La carte s'ouvre toujours sur l'île entière. Image à 1,6 m par point.
- L'image de la carte est calculée au chargement (`map_tiles` dans `client/src/models.rs`) ; scénario `BF_SCRIPT=plan`.

## Textures peintes et occlusion ambiante

- **Textures** : huit textures peintes à la main, libres de droits (CC0, sources dans `client/assets/tex/SOURCES.md`) :
  herbe, terre, sable, roche, rochers, mur de pierre, bois, feuillage. Elles se multiplient à la couleur de chaque
  matière, qui garde donc sa teinte (maisons de couleurs différentes, herbe selon le lieu).
- **Mélange par relief** : le bord des chemins suit les creux de la texture de terre, la roche affleure selon celle de l'herbe.
- **Occlusion ambiante** : une passe à mi-résolution assombrit les coins, le dessous des meubles et le pied des objets,
  à partir de la profondeur de l'image. Réglage « Occlusion ambiante » dans les paramètres ; `BF_AO=0` pour comparer.

## Végétation, véhicules et finition de l'image

- **Vent** : le feuillage et l'herbe ondulent (souplesse et décalage par sommet, calculés dans le shader).
- **Arbres** : feuillage clair en haut et sombre en bas ; sapins à cinq étages dentelés, empattement et branches mortes ;
  feuillus avec racines et davantage de masses de feuilles. **Rochers** taillés à facettes, avec éboulis.
  **Buissons** à baies ou à fleurs. **Herbe** : touffes de cinq brins, fleurs, roseaux au bord de l'eau.
- **Planeur** : aile delta à panneaux de couleurs sur armature, trapèze de pilotage, câbles et rubans.
- **Dirigeable** : coque bordée à clin, pont, bastingage, bancs, lanternes, ballon à seize fuseaux ceinturé de cordages,
  dérives, brûleur, deux hélices qui tournent, sacs de lest, pavillon.
- **Finition de l'image** (réglage « Halo et lissage de l'image », `BF_POST=0` pour comparer) : halo des zones très
  claires, lissage des bords, léger contraste, vignette.
- **Ombres** adoucies (quatre lectures). **Eau** : fond turquoise visible près du bord avec reflets mouvants, plus opaque
  en vue rasante. **Lumière rebondie** chaude sous les objets.

## Campagne garnie et buissons-cachettes

- L'île porte environ 17 000 objets cassables (contre 6 000 auparavant) : deux fois plus d'arbres, de buissons et de rochers.
- Petits lieux semés dans la campagne : campements (feu, tentes, troncs), champs (meules, épouvantail, clôtures), murets de pierres sèches, poteaux et clôtures le long des chemins, panneaux à l'entrée des lieux, barques sur les rives, puits et bancs dans les hameaux et les villes.
- Gros buissons (`Thicket`) : on les traverse et on s'y cache. Vus du dehors ils sont fermés ; pour le joueur qui est dedans (caméra à moins de 4 m du centre), le feuillage est rabattu à hauteur de taille pour qu'il voie autour de lui. Ils se cassent à la pioche et aux tirs.
- Rochers taillés à facettes, falaises en dalles, textures peintes répétées sans raccord.

## Pontons, pêcheurs, bateaux et feux de camp

- 35 pontons de bois sur les rives (on marche dessus), la plupart avec un camp de pêcheurs : feu, tente, séchoir à poissons, caisses, barque amarrée.
- Barques et petits voiliers à flot sur le lac, les étangs et près des côtes.
- Feu de camp : touche Ramasser (E) à moins de 3,2 m pour l'allumer. Il brûle 25 s et rend 2 points de vie par seconde à tous les joueurs à moins de 4,5 m (jusqu'à 100). Le premier allumage est gratuit, le rallumer coûte 30 bois.
- Le feu allumé est dessiné à chaque image : langues de flamme animées, braises qui s'envolent, fumée, et une lumière chaude vacillante sur le décor et les personnages (quatre feux éclairants au plus à la fois).
- Essais : `BF_HP=40` (points de vie à l'apparition), scénario `BF_SCRIPT=feu` avec `BF_YAW`.

## Réseau routier

- Le réseau est un plan explicite (`LINKS` dans `shared/src/terrain.rs`). Les 29 liaisons entre lieux sont toutes des routes goudronnées : tour de l'île, traversées, hameaux, tour, et le phare sur une boucle. Chaque sortie de ville et chaque côté de lieu ne sert qu'à une route : deux tracés ne se superposent jamais, ils se rejoignent à un carrefour (cinq en campagne).
- Les chemins de terre ne sont que sept courts tronçons sans issue, qui quittent une route pour mener à un coin de rivage ou de campagne.
- Dans un lieu, le tracé est droit, dans l'axe de la rue ou du passage libre entre les bâtiments (`corridors`). En ville, un bras de rue n'existe que si une route en part.
- Trois ponts de pierre, tous est-ouest, là où la rivière coule du nord au sud : largeur de la route, route dans l'axe sur 16 m de chaque côté, seuil en pente à chaque bout.
- Le terrain est nivelé sous chaque liaison (chaussée plate en travers, pente lissée), et les niveaux sont raccordés aux carrefours.
- Le tracé est cuit dans quatre couches de texture (2 m par point) lues par le shader du terrain.
- Contrôle : `BF_SCRIPT=vue` avec `BF_VUE="x,z"` et `BF_ALT` survole un point ; à refaire sur chaque lieu, carrefour et pont après un changement du plan.

## Villes, équipements et ponts

- Villes : 16 bâtiments au lieu de 7 (maisons, deux villas avec piscine et haie, deux commerces dont un restaurant avec terrasse), plus un grand bâtiment qui change d'une ville à l'autre : hôtel de quatre étages, école avec balançoires, ou motel avec piscine et enseigne. Hameaux : 5 bâtiments dont une villa. Styles de bâtiment 9 à 13 (`Building::style`).
- Bords de route : six stations-service à l'américaine à la sortie des villes (auvent, pompes, boutique, grande enseigne), un abribus à chaque sortie de ville et dans chaque hameau.
- Énergie : La Centrale (nouveau lieu au sud-ouest, deux tours de refroidissement qui fument), onze éoliennes dont les pales tournent, un champ de panneaux solaires aux Meules, cinq puits de pétrole à balancier à La Fonderie.
- Ponts (`Bridge::kind`) : grand pont suspendu en acier sur la route du nord et aqueduc de pierre à la sortie du lac, tous deux hauts (on passe dessous) ; pont de pierre bas au sud ; passerelle en bois sur un chemin à l'ouest. Seul le tablier arrête le joueur.

## Bâtiments posés proprement

- Les lieux bâtis sont à des coordonnées multiples de 4 m : leurs bâtiments (trame de 4 m) sont exactement centrés sur leurs rues.
- Le terrain est nivelé sous chaque bâtiment (plate-forme à son niveau, qui déborde de 12 m de ses murs), le plat de chaque lieu déborde de 12 m de son rayon, et chaque station-service a sa plate-forme au niveau de la route. Test : le sol est à moins de 5 cm du plancher sous chaque bâtiment et jusqu'à 3 m autour.
- Aucun mur à moins de 7,5 m de l'axe d'une route (la chaussée fait 3,6 m de chaque côté). Test : `countryside_is_furnished`.
- Chaque ville a une église (style 14) : nef de pierre à toit d'ardoise, bancs, et clocher à flèche (`Steeple`) contre le pignon ouest.
- Stations-service raccordées à la route : voie d'entrée, piste de béton de chaque côté des pompes, voie de sortie (`aprons` dans `shared/src/terrain.rs`, quatrième valeur de la carte des routes).

## Portes, accès, véhicules et centrale

- Portes : un mur dont exactement une colonne est retirée sur les deux rangées du bas a une porte (`door_tiles`). Fermée, elle arrête le joueur et les tirs (`Piece::solid_edit`) ; touche Ramasser (E) pour l'ouvrir ou la fermer (`Action::Door`, `Event::Door`). Vaut pour les bâtiments de l'île et pour les murs posés par les joueurs (battant en bois, pierre ou métal selon le mur).
- Chaque bâtiment a sa porte tournée vers la rue ou la route la plus proche (`Building::door`), une allée qui en part jusqu'à cette rue (`terrain::walks` : dallée en ville, sentier ailleurs), et rien devant la porte, dedans comme dehors.
- Stations-service : dalle séparée de la chaussée par une bande d'herbe, deux voies d'accès, et une vraie boutique où l'on entre (style 15, rayonnages, frigos, comptoir).
- Véhicules : voiture, taxi, pickup, camion, camping-car, bus. Le long des rues, devant une maison sur deux, aux stations, dans trois parkings de ville, aux Entrepôts, à La Fonderie, à la centrale, aux arrêts de bus, et arrêtés sur leur voie le long des routes.
- La Centrale : réacteur, salle des machines, salle de commande, bureaux, deux dômes, voies de service, parking, clôture grillagée à deux entrées, ligne à haute tension, deux routes d'accès. Les tours de refroidissement sont creuses : on y entre par l'arche (côté sud), le courant d'air chaud (`UPDRAFT`) emporte au-dessus du sommet et l'on redescend en planeur.

## Contrôle des routes et des ponts

- Trois tests verrouillent la qualité du réseau (`shared/tests/island.rs`) : `every_bridge_can_be_walked` (un marcheur traverse chaque pont dans les deux sens sans tomber), `road_surface_report` (aucune bosse ni trou de plus de 60 cm sur une route, 80 cm sur un chemin) et `roads_are_level_across` (dévers et pente).
- Sous un tablier, les berges sont taillées (2,6 m de passage) : un pont long ne traverse plus une colline. La route reste au niveau du tablier 14 m au-delà de chaque bout, puis les cassures de pente sont arrondies.
- Aux carrefours, les routes qui traversent fixent le niveau ; celles qui s'y arrêtent s'y raccordent, et toutes restent au même niveau sur 26 m.
- La centrale n'a plus qu'un accès, par le nord (l'accès est faisait 40 % de pente). Il n'y a plus de passerelle en bois : son emplacement arrivait au pied d'une falaise.

## Aménagement par type de bâtiment

- L'ameublement est écrit par rapport à la porte de chaque bâtiment (mur du fond, mur de la porte, côtés) et dépend de son style et de son lieu : église (autel, bancs, tribune), boutique de station (comptoir, rayons, frigos), école (tableau, tables d'écolier), hôtel (réception, salon, lits aux étages), motel (accueil, lits), restaurant (bar, cuisine, tables), magasin (comptoir, rayons), usine et centrale (machines, pupitres, bureaux), hangar (rayonnages, caisses), grange (foin, outils), phare, vieille tour, habitations (salon, cuisine, repas, chambres).
- Nouveaux meubles : autel, comptoir, tableau noir, machine, pupitre de commande, cuisinière.
- Aucun faux bâtiment ni fausse entrée : le poste de garde de la centrale est un vrai bâtiment, le clocher n'a plus de porte peinte, les tentes sont fermées. Test `interiors_match_the_building` : mobilier attendu par type, et un mur réellement découpé en porte au seuil de chaque bâtiment.
