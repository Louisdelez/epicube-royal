# Architecture

## Organisation

Un espace de travail Cargo à quatre paquets :

| Paquet | Rôle |
|---|---|
| `shared` | tout ce qui doit être identique côté serveur et côté client : règles, monde, physique, tirs, protocole, génération de l'île. Aucune dépendance graphique. |
| `server` | le serveur (programme `epicube-royal-server`) : boucle à 60 pas par seconde, connexions, validation des actions. |
| `client` | le jeu (programme `epicube-royal`) : fenêtre, rendu, entrées, son, interface. |
| `tools/assetc` | conversion des modèles 3D au format du jeu ; compilé seulement sur demande. |

```
shared/src/
  consts.rs    constantes de jeu (vitesses, portées, dégâts)
  world.rs     grille, pièces, matériaux, éditions, portes, bâtiments de l'île
  physics.rs   déplacement et collisions du joueur
  raycast.rs   tirs : rayon contre pièces, décor, joueurs, terrain
  terrain.rs   relief, lieux, réseau routier, ponts, nivellement
  props.rs     décor cassable : arbres, rochers, véhicules, meubles…
  protocol.rs  messages entre client et serveur
client/src/
  main.rs      boucle de la fenêtre, scénarios de démonstration
  game.rs      état du jeu côté joueur, prédiction, interface
  gfx.rs       rendu wgpu : passes, cibles, tampons
  shader.wgsl  tous les shaders
  mesh.rs      maillages des pièces et du terrain
  scenery.rs   maillages du décor et des bâtiments
  character.rs personnage articulé et animations
  models.rs    chargement des modèles, textures, carte de l'île
  local_server.rs  serveur local lancé par le jeu quand il n'y en a pas
  hud.rs, fx.rs, settings.rs
```

## Portabilité

Le code est le même pour macOS, Linux et Windows. Les seules différences tiennent en trois endroits :

- `client/build.rs` : sous macOS, ajoute les emplacements de MoltenVK au chemin de recherche des bibliothèques.
- `client/src/settings.rs` : dossier des réglages propre à chaque système.
- `client/src/hud.rs` : liste des polices système essayées.
- `client/src/local_server.rs` : nom de l'exécutable du serveur, et pas de fenêtre de console pour lui sous Windows.
- `client/src/main.rs` : sous Windows, la version finale s'ouvre sans fenêtre de console.

Le rendu passe par wgpu sur Vulkan partout (via MoltenVK sous macOS ; sans MoltenVK, le jeu se rabat sur Metal natif, que le joueur peut aussi choisir d'office). Les touches sont lues par position physique, donc indépendamment de la disposition du clavier.

## Réseau

- UDP, protocole maison sérialisé avec `serde` et `bincode`.
- **Client vers serveur** : les entrées numérotées à chaque pas (les dernières sont répétées contre la perte de paquets), et les actions (poser, éditer, tirer, ouvrir…) avec accusé de réception.
- **Serveur vers client** : un instantané des joueurs 30 fois par seconde, et les événements du monde, fiables et ordonnés.
- Le client prédit ses propres déplacements avec la même physique que le serveur, puis se recale ; les autres joueurs sont interpolés.
- Sur l'île, client et serveur calculent le même monde de départ : seuls les écarts sont transmis.
- Le personnage choisi est annoncé à la connexion (`Hello`), changé en partie par l'action `Character`, et redistribué à tous dans la liste des joueurs (`Roster`). Le serveur ne fait que le transmettre : il n'a aucun effet sur le jeu.

## L'île

Tout est calculé par formules, sans fichier de carte : un même code donne le même résultat partout.

1. **Relief** (`terrain.rs`) : bruit, montagnes, lac, étangs, rivières, sur une grille d'un point tous les 8 m, lissée.
2. **Lieux** : aplanis à un niveau multiple de la hauteur d'étage.
3. **Routes** : un plan explicite (`LINKS`) de liaisons entre lieux et carrefours, tracées en courbes lisses ; un profil en long par route ; le terrain est nivelé dessous. Les ponts sont posés là où une route franchit l'eau.
4. **Bâtiments** (`world.rs`) : faits des mêmes pièces que celles des joueurs, avec une porte tournée vers la rue et une allée jusqu'à elle.
5. **Décor** (`props.rs`) : environ 18 000 objets, placés par règles et rangés dans une grille de 16 m.

## Rendu

- Le monde est un seul grand tampon de sommets, découpé en zones chargées selon la distance (versions détaillées, moyennes et lointaines).
- Passes : ombres, profondeur, occlusion ambiante à mi-résolution, couleur, puis finition (halo lumineux, lissage des bords, contraste).
- Les matières (herbe, roche, routes, murs, feuillage…) sont dessinées dans le shader ; le tracé des routes y arrive par une texture de distances.

## Distribution

- **Releases GitHub** : une étiquette `v…` lance `.github/workflows/release.yml`, qui compile le jeu et le serveur pour Linux, Windows et macOS (Apple et Intel) et attache une archive par système, nommée `epicube-royal-<version>-<système>-<architecture>`.
- **Epicube Hub** : la fiche du jeu `epicube-royal` est liée au dépôt GitHub. Le serveur du Hub relit la dernière release, reconnaît chaque archive à son nom et propose la mise à jour aux joueurs. L'exécutable lancé est `epicube-royal` ; les réglages vivent hors du dossier du jeu (`%APPDATA%`, `~/.config`), rien n'est donc à conserver lors des mises à jour.

## Tests

```bash
cargo test
```

- `shared` : règles de pose, effondrement, éditions, collisions, tirs.
- `shared/tests/island.rs` : le monde généré lui-même. Entre autres : chaque bâtiment est posé sur du plat, à l'écart des routes, avec une vraie porte dégagée et une allée ; son mobilier correspond à ce qu'il est ; chaque pont se traverse à pied dans les deux sens ; pas de bosse sur les routes ; les cheminées de la centrale soulèvent bien le joueur.
- `server/tests` : un vrai serveur et des clients automatiques, de la connexion à la récolte.

## Variables d'essai

Le client et le serveur lisent quelques variables d'environnement pour les essais automatiques : `BF_DEMO` et `BF_SCRIPT` (scénario rejoué avec captures), `BF_HEADLESS` (fenêtre cachée), `BF_SPAWN="x,z"` (point d'apparition), `BF_NOLOBBY` (partie lancée tout de suite), `BF_VUE="x,z"` et `BF_ALT` (survol d'un point), `BF_BENCH` (mesure de performances).
