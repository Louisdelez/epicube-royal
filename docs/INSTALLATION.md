# Installation

Le plus simple est de passer par [Epicube Hub](https://epicube.ch), qui installe le jeu et ses mises à jour. Cette page décrit l'installation à la main et la compilation.

Epicube Royal dessine avec **Vulkan** (et, sous macOS, avec Metal si MoltenVK n'est pas installé). Le moteur et la carte graphique réellement utilisés s'affichent dans le titre de la fenêtre.

L'archive contient le jeu et le serveur. Pour jouer seul, il suffit de lancer le jeu : il démarre lui-même le serveur.

## Windows 10 et 11

**Jouer.** Décompresser l'archive et lancer `epicube-royal.exe`. Il faut un pilote graphique qui gère Vulkan : c'est le cas de tous les pilotes récents NVIDIA, AMD et Intel. Si le jeu annonce « aucune carte graphique compatible Vulkan », mettre le pilote à jour depuis le site du fabricant. Au premier lancement du serveur, Windows demande d'autoriser le programme sur le réseau : accepter, sinon les autres joueurs ne peuvent pas se connecter.

**Compiler.** Installer [Rust](https://rustup.rs) avec la chaîne MSVC (le programme d'installation propose les « Build Tools for Visual Studio »), puis :

```powershell
cargo build --release
```

## Linux

**Jouer.** Il faut Vulkan et une sortie son ALSA (PipeWire et PulseAudio la fournissent).

```bash
# Debian, Ubuntu
sudo apt install libvulkan1 mesa-vulkan-drivers libasound2
# Fedora
sudo dnf install vulkan-loader mesa-vulkan-drivers alsa-lib
# Arch
sudo pacman -S vulkan-icd-loader alsa-lib
```

`vulkaninfo --summary` (paquet `vulkan-tools`) doit lister la carte graphique. Le jeu fonctionne sous X11 et sous Wayland.

**Compiler.** En plus de [Rust](https://rustup.rs), les en-têtes du son et de l'affichage :

```bash
# Debian, Ubuntu
sudo apt install build-essential pkg-config libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev
# Fedora
sudo dnf install gcc pkgconf-pkg-config alsa-lib-devel systemd-devel wayland-devel libxkbcommon-devel
cargo build --release
```

## macOS 12 et plus

Le jeu fonctionne tel quel : il utilise Vulkan si MoltenVK est installé, sinon Metal, natif sur tous les Mac. Pour forcer Vulkan, installer MoltenVK avec [Homebrew](https://brew.sh) :

```bash
brew install molten-vk vulkan-loader
```

**Jouer.** Décompresser l'archive (`macos-arm64` pour les Mac à puce Apple, `macos-x86_64` pour les Mac Intel). Les programmes ne sont pas signés : au premier lancement, clic droit sur le programme puis « Ouvrir », ou retirer la quarantaine :

```bash
xattr -d com.apple.quarantine epicube-royal epicube-royal-server
./epicube-royal
```

Installé par Epicube Hub, le jeu n'a pas cette quarantaine.

**Compiler.** [Rust](https://rustup.rs) et les outils en ligne de commande d'Xcode (`xcode-select --install`), puis `cargo build --release`.

## Réglages

Les réglages (touches, sensibilité, affichage, pseudo) sont enregistrés dans :

| Système | Fichier |
|---|---|
| Windows | `%APPDATA%\Epicube Royal\settings.cfg` |
| Linux, macOS | `~/.config/epicube-royal/settings.cfg` (ou sous `$XDG_CONFIG_HOME`) |

## Police d'affichage

Le jeu utilise une police grasse déjà présente sur le système (Impact ou Arial sous macOS et Windows ; DejaVu, Liberation, Ubuntu ou Noto sous Linux). Pour en imposer une autre : `EPICUBE_FONT=/chemin/vers/police.ttf`.

## Performances

La compilation `--release` optimise tout le programme d'un bloc : elle prend plusieurs minutes. Pour une version réglée sur le processeur de sa propre machine (à ne pas distribuer) :

```bash
RUSTFLAGS="-C target-cpu=native" cargo build --release
```

Dans Paramètres : échelle de rendu, ombres, occlusion ambiante, finition de l'image et limite d'images par seconde.
