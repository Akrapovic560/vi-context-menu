# Problèmes connus

Relevés à la lecture du code (version 1.3.0). Rien n'a été compilé ni testé, et rien n'est corrigé.

## Bugs

| # | Problème | Où | Conséquence | Piste de correction | Certitude |
|---|----------|----|-------------|---------------------|-----------|
| 1 | « Soigner » un personnage ne vérifie pas que la vie max est supérieure à 0 | `src/context.rs:641` | Si le jeu répond 0, le personnage meurt au lieu d'être soigné | Réutiliser `restore_health`, qui fait déjà la vérification | Vu dans le code |
| 2 | En noclip, les touches sont lues même quand le jeu n'est pas au premier plan | `src/trainer.rs:45` et `284` | Taper dans une autre fenêtre peut déplacer le personnage, si le jeu tourne en arrière-plan | Vérifier que le jeu est devant avant de lire les touches | Vu dans le code, effet à tester |
| 3 | À l'éjection, la DLL n'attend que 2 secondes le script du jeu | `src/lib.rs:97` | Si le jeu ne répond pas (en pause par exemple), réglages non sauvés, effets non annulés, plantage possible | Ne pas décharger tant que le script n'a pas répondu | À tester |
| 6 | « Ouvrir la porte » ajoute 90° au cap actuel à chaque clic | `src/context.rs:607` | Deux clics tournent la porte de 180°. « Fermer » sans avoir ouvert la tourne aussi. | Retenir le cap fermé et viser un angle fixe | Vu dans le code |
| 7 | La distance affichée est mesurée depuis la caméra | `src/context.rs:417` | En vue à la troisième personne, elle est plus grande que la vraie distance au joueur | Mesurer depuis le joueur | Vu dans le code |
| 8 | En noclip, le personnage monte tout seul sans rien toucher | `src/trainer.rs:302` et `src/game.rs:33` | Vol impossible à contrôler | Garder la position en mémoire au lieu de la relire à chaque image (voir `AMELIORATIONS.md`, point 7) | Constaté en jeu, cause à confirmer |

## Sécurité

| # | Problème | Où | Détail |
|---|----------|----|--------|
| 4 | La mise à jour vérifie les fichiers avec un `SHA256SUMS` pris dans la même release | `src/bin/launcher.rs:207` | Protège d'un téléchargement abîmé, pas d'un compte GitHub piraté. Il faudrait signer les releases. |
| 5 | Le workflow a le droit d'écriture (`contents: write`) sur tous les déclencheurs | `.github/workflows/build.yml:9` | Seule la publication d'une release en a besoin. À limiter à un job séparé. |

## Nettoyage

- `src/settings.rs:2` et `src/log.rs:1` parlent de `%APPDATA%\mod_menu_vi`. Le vrai dossier est `vi_context_menu`.
- `src/trainer.rs:283` dit « Ctrl descend » en noclip. Le code utilise la touche C.
- `THIRD-PARTY-NOTICES.md` : le titre « Landmark positions » est placé au-dessus du texte sur `rob.rs`. `data/locations.txt` n'existe pas.
- Du code et des textes venus de VI Mod Menu ne servent plus ici. `#![allow(dead_code)]` les cache.

