# Smooth, fork de smattoir

Fork de [fursonek/smooth](https://github.com/fursonek/smooth) (GPL-3.0) qui suit l'original automatiquement et y ajoute quelques fonctions.
Le mode d'emploi du programme est le [README d'origine](../README.md).

## Synchronisation

[`fork.yml`](workflows/fork.yml) tourne toutes les six heures :

1. il fusionne la dernière version publiée de l'original ou, si elle est déjà là, son `main` ;
2. il lance tous les tests sur le résultat, sans rien pousser ;
3. si tout passe, `main` avance. En cas de conflit ou de test en échec, `main` ne bouge pas ; un conflit ouvre aussi une issue avec la liste des fichiers.

Pour la lancer tout de suite : `gh workflow run fork.yml -R smattoir/smooth`.

## Versions

À chaque version de l'original, le fork publie la sienne : 0.7.1 donne 0.7.100, puis 0.7.101, 0.7.102… pour les changements propres au fork.
Le numéro n'est écrit que pendant la compilation, jamais dans `Cargo.toml`. La mise à jour intégrée au programme regarde les versions de ce fork,
sinon elle remplacerait le programme par celui de l'original.

Pour publier un changement du fork : `gh workflow run fork.yml -R smattoir/smooth -f release=true`.

## Ajouter une fonction sans casser la synchronisation

L'original change très vite, surtout `shell/src/app.rs`, `config.rs`, `state.rs`, `views/settings.rs` et les fichiers de langue. Donc :

- le code du fork va dans ses propres fichiers, ou mieux dans son propre crate sous `crates/` ;
- dans les fichiers de l'original, seulement les quelques lignes qui l'appellent ;
- ne pas reformater, renommer ni déplacer ce qui vient de l'original ;
- du code repris de [PixelPerch](https://github.com/Rover1218/PixelPerch) (MIT) garde sa notice de copyright dans le fichier.

## Fichiers propres au fork

| | |
|---|---|
| `.github/README.md`, `.github/workflows/fork.yml` | ce texte et la synchronisation |
| `crates/core/src/release.rs` | une ligne : `REPO` désigne ce fork |
