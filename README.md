# RustFox 🦊

Un navigateur web léger écrit en **Rust**. Il fait ses recherches avec les **mêmes moteurs que Firefox**
(Google, Bing, DuckDuckGo, Qwant, Wikipédia), en utilisant les mêmes adresses de recherche que Firefox.

## Deux moteurs d'affichage (version 0.5)

- **WebView2** (par défaut) : le moteur de Microsoft Edge (Chromium), compatible avec tous les sites.
- **Servo** (expérimental) : le moteur web écrit en Rust, créé à l'origine par Mozilla
  ([servo.org](https://servo.org), licence MPL-2.0). Plus léger, mais beaucoup de sites s'affichent
  encore mal et les vidéos ne sont pas prises en charge. Code dans `servo-engine/`.

On change de moteur dans **Paramètres → Moteur d'affichage**, ou via **⋮ → Ouvrir avec Servo**.
Les deux moteurs partagent les favoris, l'historique et les réglages.

## Compilation

GitHub Actions compile tout automatiquement à chaque envoi sur `main` (onglet **Actions**,
artefact **RustFox-Setup**). Le moteur Servo prend beaucoup plus de temps à compiler que le reste.

## Nouveautés de la version 0.4

- **Bloqueur de pubs et de traqueurs** (liste [StevenBlack/hosts](https://github.com/StevenBlack/hosts), licence MIT),
  pubs vidéo YouTube sautées, bouclier dans la barre d'adresse pour le désactiver sur un site
- **Suggestions** dans la barre d'adresse : historique, favoris et suggestions du moteur
- **Restauration des onglets** au démarrage (chargés à la demande) et `Ctrl+Maj+T`
- **Icônes des sites** dans les onglets
- **Mots de passe et remplissage automatique** (WebView2), réglables dans les Paramètres
- **Menu ⋮** et page **Paramètres**, mise en veille des onglets inactifs, mode économie de mémoire
- Nouveau thème gris chaud

## Ce qu'il sait faire (version 0.2)

- **Onglets** : `Ctrl+T` nouvel onglet, `Ctrl+W` fermer, `Ctrl+Tab` / `Ctrl+1…9` pour changer,
  clic molette pour fermer, glisser-déposer pour réorganiser
- **Onglets privés** (`Ctrl+Maj+N`) : ni historique ni cookies conservés
- **Favoris** (☆ ou `Ctrl+D`, liste avec `Ctrl+B`), affichés sur la page « Nouvel onglet »
- **Historique** (`Ctrl+H`) avec recherche et suppression
- **Téléchargements** (`Ctrl+J`) avec barre de progression, annulation, « Ouvrir » et « Afficher dans le dossier »
- **Le moteur de recherche choisi est mémorisé**
- **Zoom** `Ctrl +` / `Ctrl -` / `Ctrl 0` ou Ctrl + molette, **recherche dans la page** `Ctrl+F`, **plein écran** `F11`

- Une barre d'adresse comme celle de Firefox : tape une adresse (`rust-lang.org`) pour l'ouvrir,
  ou n'importe quel texte pour lancer une recherche
- Un menu pour choisir le moteur de recherche
- Les boutons Précédent / Suivant / Actualiser / Accueil
- Une page d'accueil avec une barre de recherche
- Raccourcis : `Ctrl+L` (barre d'adresse), `F5` (actualiser), `Alt+←` / `Alt+→`
- Les liens qui veulent s'ouvrir dans un nouvel onglet s'ouvrent dans la même fenêtre
- Ne pèse que quelques Mo, parce qu'il utilise le moteur d'affichage déjà installé sur ton système

## Installation

### 1. Installer Rust
Va sur https://rustup.rs et suis les instructions.

### 2. Installer ce qu'il faut selon ton système
- **Windows 10/11** : rien de plus (WebView2 est déjà installé). Il faut juste les
  « Build Tools for Visual Studio » (cochés par défaut quand tu installes Rust).
- **macOS** : `xcode-select --install`
- **Linux (Ubuntu/Debian)** :
  `sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev build-essential`

### 3. Compiler et lancer
```bash
cd rustfox
cargo run --release
```
L'exécutable optimisé se trouve ensuite dans `target/release/` (`rustfox.exe` sous Windows).

## Optimisations
Le profil `release` dans `Cargo.toml` active : `opt-level = 3`, LTO complète,
`codegen-units = 1`, `panic = "abort"` et `strip`. Le programme est donc aussi rapide et léger que possible.
La première compilation en release prend quelques minutes, c'est normal.

## Organisation du code
- `src/main.rs` : la fenêtre, la logique de la barre d'adresse, les moteurs de recherche
- `src/toolbar.html` : l'apparence de la barre d'outils
- `src/start.html` : la page d'accueil

Pour ajouter un moteur de recherche, ajoute une ligne dans la liste `ENGINES` de `src/main.rs`.

## Créer l'installateur Windows (RustFox-Setup.exe)
Le dossier `installer/` contient le script NSIS (`rustfox.nsi`). Après avoir compilé
`rustfox.exe` en release pour Windows, lance `makensis installer/rustfox.nsi`.
L'installateur :
- installe RustFox dans `%LOCALAPPDATA%\Programs\RustFox` (pas besoin d'être administrateur)
- crée les raccourcis Bureau et menu Démarrer (ils sont optionnels)
- vérifie que Microsoft Edge WebView2 est présent et propose de l'installer s'il manque
- ajoute RustFox dans « Applications installées » pour pouvoir le désinstaller
