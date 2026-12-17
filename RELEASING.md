# Publier une nouvelle version (mémo pour le mainteneur)

1. **Changer le numéro de version** (un brouillon pas encore publié est simplement remplacé) dans `Cargo.toml` (`version = "0.11.0"`), `installer/lynxi.nsi`
   (`VERSION` et `VIProductVersion`) et `assets/lynxi.rc`.
2. **Écrire les nouveautés** dans `CHANGELOG.md`, dans une section `## [0.11.0]` en haut du fichier :
   elle devient automatiquement le texte de la version sur GitHub.
3. Sur GitHub : onglet **Actions** → **Release** → **Run workflow** (laisser « bêta » coché tant que
   Lynxi est en bêta) → **Run workflow**.
   Avant de créer le brouillon, GitHub vérifie tout sous Windows (tests, Clippy, numéros de
   version identiques partout, démarrage de Lynxi). Si une vérification échoue, aucun brouillon
   n'est créé : l'onglet Actions montre laquelle.
4. Quand c'est terminé (environ 15 minutes) : onglet **Releases** → le brouillon « Lynxi 0.11.0 » →
   télécharger **Lynxi-Setup.exe** (il va dans Téléchargements).
5. **Signer la version** sur ton PC : faire `git pull`, puis double-cliquer sur
   `tools\lynxi-sign\signer.bat`. Appuyer sur Entrée pour garder le numéro de version proposé, taper le
   mot de passe de la clé. Le fichier **Lynxi-Setup.exe.sig** apparaît dans Téléchargements.
6. Sur le brouillon : **Edit** → glisser **Lynxi-Setup.exe.sig** dans la zone des fichiers → relire →
   **Publish release**.

Sans le fichier `.sig`, ou avec une signature faite par une autre clé, les Lynxi installés **ne
proposent pas** la mise à jour. Ne signe que des versions que tu as lancées toi-même.

Dès que la version est publiée, les Lynxi déjà installés la proposent à leurs utilisateurs
(vérification une fois par jour, ou Paramètres → À propos → Rechercher les mises à jour).

Les mises à jour ne marchent que si le dépôt est **public** : GitHub cache les versions d'un dépôt privé.

## La clé de signature

Lynxi n'installe une mise à jour que si elle est signée par ta clé privée. Cette clé est sur ton PC
(`C:\Users\<toi>\Lynxi-cle-privee.key`), protégée par un mot de passe, et **jamais sur GitHub** :
même quelqu'un qui prendrait le contrôle de ton compte GitHub ne pourrait pas envoyer une fausse mise
à jour aux utilisateurs.

- Elle se crée une seule fois avec `tools\lynxi-sign\creer-cle.bat`, qui affiche la clé publique à
  mettre dans `UPDATE_KEY` (`src/update.rs`).
- **Garde une copie** du fichier `.key` sur une clé USB et le mot de passe dans un endroit sûr. Si la
  clé est perdue, les Lynxi déjà installés ne pourront plus se mettre à jour tout seuls : il faudrait
  que chaque utilisateur réinstalle Lynxi à la main.
- Ne l'envoie jamais à personne (mail, chat, dépôt).
- `signer.bat` et `creer-cle.bat` ont besoin de Rust (`cargo`), comme pour compiler Lynxi.
