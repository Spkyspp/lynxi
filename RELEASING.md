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
   **Edit** → relire → **Publish release**.

Dès que la version est publiée, les Lynxi déjà installés la proposent à leurs utilisateurs
(vérification une fois par jour, ou Paramètres → À propos → Rechercher les mises à jour).

Les mises à jour ne marchent que si le dépôt est **public** : GitHub cache les versions d'un dépôt privé.
