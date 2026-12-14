# Idées d'améliorations

Liste d'idées, pas encore un plan. Rien n'est développé.

## Mes idées

### 1. Gestion des armes
- Se donner l'arme qu'on veut.
- La personnaliser comme on veut.
- La sauvegarder sur nous.

**Ce qui existe déjà :** `src/rob.rs` sait mettre une arme dans l'inventaire du joueur (pour le vol), seulement sur la version « Xbox Series 1.0.2.1 » du jeu.
**Ce qui manque :** une liste des armes dans `data/`, un menu pour les choisir.
**À vérifier :** que le don marche pour n'importe quelle arme, et que le jeu permet de la personnaliser (aucune fonction pour ça dans le projet).
**Sauvegarde :** enregistrer les armes choisies et les redonner au chargement.

#### Effets des armes

| Option | Contrôle | Faisabilité |
|--------|----------|-------------|
| Sans recul | Case à cocher | À vérifier : aucune fonction pour ça dans le projet |
| Multiplicateur de dégâts | Curseur (par exemple de 0,5x à 10x) | À vérifier : aucune fonction pour ça dans le projet |
| Munitions explosives | Case à cocher, puissance au curseur | L'explosion existe (`ADD_EXPLOSION`). Il faut savoir quand le joueur tire et où la balle touche. |
| Tirer des voitures | Case à cocher, choix du véhicule et de la vitesse | La création et la vitesse existent (`spawn_vehicle`, `SET_ENTITY_VELOCITY`). Il faut détecter le tir. |

**Si le jeu ne donne pas le point d'impact :** lancer un rayon depuis la caméra (déjà fait pour la visée du menu) au moment du clic. Moins précis, et un clic n'est pas toujours un tir (rechargement, chargeur vide).

**Pour « tirer des voitures » :** la création prend quelques images, donc limiter la cadence, et supprimer les voitures tirées après quelques secondes pour ne pas encombrer le jeu.

### 2. Voitures
- Faire apparaître une voiture à partir de son nom.
- Avoir un catalogue de toutes les voitures.

**Ce qui existe déjà :** presque tout. La création de véhicule (`spawn_at` dans `src/trainer.rs`) et la liste des véhicules avec leurs catégories (`data/vehicles.txt`, 327 modèles). Aucun menu ne les utilise.
**Ce qui manque :** les pages du catalogue par catégorie, et la saisie de texte pour chercher par nom.
**À vérifier :** les variantes (« Wrapped », « Black ») ont des `presets` que la création actuelle n'applique pas.

### 3. ESP pour voir les PNJ et les véhicules
- Cadre autour des PNJ, même derrière un mur, avec distance et vie.
- La même chose sur les véhicules, avec des couleurs et la distance.

**Couleurs proposées (réglables)**

| Cible | Couleur selon |
|-------|---------------|
| PNJ | vivant, mort, armé, police |
| Véhicule | ouvert, verrouillé, occupé, police, valeur à la revente |

**Affichage**
- Distance mesurée depuis le joueur (voir problème 7).
- Sur les véhicules : nom et prix, déjà connus du projet (`data/sale_values.txt`, `src/info.rs`).
- PNJ et véhicules activables séparément, avec une portée maximale pour ne pas surcharger l'écran.

**Ce qui existe déjà :** le calque d'affichage (`src/overlay.rs`), la position et l'angle de la caméra (`src/game.rs`).
**Ce qui manque :** convertir une position du monde en position à l'écran (l'inverse de `probe` dans `src/context.rs`).
**À vérifier en premier :** comment obtenir la liste des PNJ et des véhicules autour du joueur. Le projet n'a aucune fonction pour ça, et toute l'idée en dépend.

### 4. Précision des distances et des angles

**Distances**

| Aujourd'hui | Amélioration | Où |
|-------------|--------------|----|
| La distance affichée et la portée partent de la caméra, pas du joueur | Viser avec la caméra, mais mesurer depuis le joueur | `src/context.rs:379` et `417` |
| Le crochetage demande d'être à 4 m du centre du véhicule | Mesurer jusqu'à la porte visée (un bus est bien plus long qu'une moto) | `src/context.rs:1051` |
| Capot et coffre : au-delà de 1,4 m du centre, pour tous les véhicules | Adapter à la taille du modèle (à vérifier : le jeu la donne-t-il ?) | `src/context.rs:278` |
| Près du curseur, le premier objet touché gagne | Prendre le plus proche du curseur | `src/context.rs:442` |
| Distance arrondie au mètre | Une décimale sous 10 m | `src/context.rs:473` |

**Angles**

| Aujourd'hui | Amélioration | Où |
|-------------|--------------|----|
| L'unité de la caméra (degrés ou radians) est devinée à chaque appel | La mesurer une fois en jeu, puis la fixer | `src/game.rs:102` |
| Le cap des entités est supposé en radians, sans vérification | Le vérifier en jeu | `src/context.rs:502` |
| Le roulis de la caméra est ignoré : la visée dévie quand elle penche | L'ajouter au calcul du rayon | `src/context.rs:369` |
| Le champ de vision est supposé vertical et en degrés, sinon 50 | Le vérifier en jeu | `src/context.rs:365` |
| Le cap grandit sans limite quand on tourne un objet | Le garder entre 0 et 2π | `src/context.rs:705` |
| Sur une pente, avancer ou pousser donne une distance un peu plus courte | Normaliser la direction à l'horizontale | `src/context.rs:697`, `src/trainer.rs:109` |

**Comment garantir la précision :** regrouper ces calculs dans un seul module (`geometry.rs`) avec des tests. Les valeurs venant du jeu (unités, champ de vision) doivent être vérifiées en jeu, les tests seuls ne suffisent pas.

### 5. Mettre en évidence la cible
- Un PNJ visé est mis en évidence (opacité ou autre).
- Une voiture visée aussi, avec la porte sélectionnée dans une autre couleur.
- À garder tant que son menu est ouvert.

**Ce qui existe déjà :** le menu sait ce qui est visé et quelle partie du véhicule (porte, capot, coffre), dans `src/context.rs`. Le calque sait dessiner des rectangles de couleur.

| Façon de faire | Pour | Contre |
|----------------|------|--------|
| Changer l'opacité (`SET_ENTITY_ALPHA`, déjà dans le projet) | Très simple | Modifie l'entité : il faut la remettre comme avant (visée perdue, menu fermé, éjection). Ne peut pas colorer une seule porte. |
| Dessiner un cadre et une marque sur la porte, dans notre calque | Ne touche pas au jeu, couleurs libres, sert aussi à l'ESP | Il faut convertir les positions du monde vers l'écran. Cadre autour de la cible, pas un contour exact. |
| Contour dessiné par le jeu lui-même | Le plus beau | À vérifier : on ne sait pas si GTA VI le permet. |

**Choix conseillé :** le dessin dans notre calque.

**À vérifier :** peut-on obtenir la taille du modèle et la position des portes ? Sinon, la porte sera placée par estimation. Le point 4 (précision) doit passer avant.

### 6. Garde-robe
- Modifier son personnage comme on veut.
- Mettre les habits qu'on veut, ou les enlever (nudité comprise, si le jeu le prévoit).
- Sauvegarder la tenue.

**Ce qui existe déjà :** un sous-menu « Apparence » sur soi (invisible, opacité, nettoyer le sang), et la sauvegarde des réglages (`src/settings.rs`). Aucune fonction pour les habits dans le projet.

**À vérifier en premier :** quelle fonction du jeu change les habits, et comment lister les vêtements disponibles. Toute l'idée en dépend. Kerosene est le premier endroit où chercher.

**À prévoir :**
- Pages par partie : tête, haut, bas, chaussures, accessoires.
- Aperçu immédiat, avec un retour à la tenue d'avant.
- Plusieurs tenues sauvegardées, avec un nom.
- Remettre la tenue si le jeu la change (mission, cinématique, rechargement).

### 7. Noclip : ne plus monter tout seul

**Constaté :** sans toucher à rien, le personnage monte.

**Cause probable (à confirmer) :** à chaque image, le noclip lit la position (`GET_ENTITY_COORDS`) puis la réécrit (`SET_ENTITY_COORDS`), même sans touche enfoncée (`src/trainer.rs:302`). Si le jeu pose l'entité un peu plus haut que la hauteur demandée, ce qui est le cas dans GTA V pour les personnages, l'écart s'ajoute à chaque image.

**Comment le confirmer :**
- En noclip, sans rien toucher, ouvrir son menu plusieurs fois : la valeur Z augmente.
- Sans noclip, sur un objet, « Vers la droite » plusieurs fois : si Z augmente aussi, c'est bien la fonction de placement.

**Correction proposée :**
- Garder la position en mémoire pendant le noclip et n'y ajouter que les déplacements demandés.
- Mesurer l'écart de hauteur une fois et le retirer, ou trouver une fonction du jeu qui place sans décalage.
- Vérifier les autres usages du placement (`src/game.rs:33`) : ils peuvent avoir le même écart.

**Autre cause possible :** les touches sont lues même hors du jeu (problème 2). Espace tapé dans une autre fenêtre fait monter.

**Confort en plus :** vitesse réglable à la molette, vol dans la direction où regarde la caméra, vitesse indépendante des images par seconde.

### 8. Argent, BuckMe et butin

Pour le solo uniquement.

**Mes idées**
- Enlever la limite de BuckMe, et pouvoir la remettre.
- Se donner de l'argent.
- Faire apparaître un sac avec des objets pour 300 000 $, par exemple.

**Autres idées dans le même genre**
- Choisir un montant exact, ou remettre son argent à une valeur précise.
- Choisir où va l'argent : en poche, sur le compte BuckMe ou en épargne familiale.
- Argent illimité, en option à activer et désactiver.
- Sac de butin réglable : valeur, contenu (billets, bijoux, montres) et nombre de sacs.
- Se donner des objets de l'inventaire (consommables, outils).
- Lever aussi la limite d'argent en poche.
- Mettre à jour l'affichage de l'argent tout de suite, et pas après le prochain achat.

**Ce qui existe déjà :** `src/rob.rs` verse de l'argent dans le porte-monnaie, avec un plafond de 20 000 $ (`WALLET_CAP`), seulement sur la version « Xbox Series 1.0.2.1 ».

**Sur BuckMe (d'après des guides en ligne, à vérifier en jeu) :** 20 000 $ maximum en poche. La limite du compte monte par paliers avec l'histoire, de 15 000 $ à 2 000 000 $.

**À vérifier en premier :**
- Comment le jeu stocke la limite BuckMe et le solde : rien dans le projet n'y touche.
- Comment créer un sac ramassable avec une valeur.

**À prévoir :** retenir la limite d'origine pour la remettre, et faire une copie de la sauvegarde avant, car un solde modifié peut y rester.

### 9. Personnaliser et sauvegarder les véhicules

**Idée :** modifier un véhicule comme on veut, puis le sauvegarder.

**À personnaliser**
- Peinture : couleurs, finition, motifs.
- Carrosserie : pare-chocs, aileron, capot, jupes.
- Jantes, pneus, vitres teintées, plaque, néons, klaxon.
- Performances : moteur, freins, transmission, turbo.
- Traceur : le mettre ou l'enlever.

**Sauvegarde**
- Plusieurs véhicules avec un nom, dans un « garage » (rejoint l'idée « Garage » plus bas).
- Les refaire apparaître avec toutes leurs modifications.
- « Revenir comme avant » tant qu'on n'a pas validé.

**Ce qui existe déjà :** la lecture des pièces montées sur un véhicule (`GET_MOD_ITEMS_ON_VEHICLE`, utilisée dans `src/info.rs` pour le traceur), la création de véhicules, et des variantes avec `presets` dans `data/vehicles.txt`.

**À vérifier en premier :** comment monter une pièce, changer la couleur et appliquer un `preset`. Le projet ne sait que lire les pièces.

### 10. Police JetBrains Mono

**Idée :** afficher le menu avec la police JetBrains Mono.

**Aujourd'hui :** le texte est en « Segoe UI » (`src/overlay.rs:218`).

**À prévoir**
- JetBrains Mono n'est pas installée d'origine sur Windows : mettre le fichier `.ttf` dans la DLL et le charger au démarrage (`AddFontMemResourceEx`).
- Ajouter sa licence (SIL Open Font License) dans `THIRD-PARTY-NOTICES.md`.
- La police est plus large : vérifier que les longues lignes ne dépassent pas du menu.
- Refaire les images du README.

## Autres idées

| Idée | Description | Effort estimé |
|------|-------------|---------------|
| Catalogue de personnages et d'animaux | Faire apparaître un PNJ ou un animal par son nom. La liste est déjà là (`data/peds.txt`). Il faudra une fonction de création de PNJ. | Moyen |
| Toutes les météos | Le menu en propose 7, `data/weather_types.inc` en contient plus de 160. | Petit |
| Favoris | Garder en haut du menu les actions les plus utilisées. | Moyen |
| Garage | Sauvegarder une voiture et la refaire apparaître plus tard. | Moyen |
| Gardes du corps | Des PNJ qui suivent le joueur et le défendent. Les actions « Me suivre » et « M'attaquer » existent déjà. | Moyen |
| Annuler | Revenir en arrière après avoir déplacé ou tourné un objet. | Moyen |

## Autres points trouvés dans le code

| Point | Aujourd'hui | Amélioration | Où |
|-------|-------------|--------------|----|
| Manette | Le panneau F2 bloque la croix et les boutons A/B, mais ne les lit pas | Piloter le panneau à la manette | `src/lib.rs:150` |
| Suppression | « Supprimer » agit tout de suite, alors que ça peut bloquer une mission | Demander une confirmation | `src/context.rs:545` |
| Remise à zéro | À l'éjection, les PNJ et objets figés, invisibles ou traversables restent ainsi | Les retenir et tout annuler, avec aussi un bouton « Tout annuler » | `src/lib.rs:131` |
| Noms | Beaucoup de modèles s'affichent avec leur code interne (`cs_abe_gonzales`) | Afficher des noms lisibles | `src/data.rs:70` |
| Positions | 3 positions dans le menu alors que 5 sont prévues, sans nom | Proposer les 5 et pouvoir les nommer | `src/context.rs:212` |
| Fluidité | Jusqu'à 9 rayons par image quand on vise le sol, avec la caméra relue à chaque fois | Lire la caméra une seule fois par image | `src/context.rs:436` |
| Traductions | Un texte sans traduction reste en français, sans alerte | Ajouter un test qui vérifie que tout est traduit | `src/lang.rs:9` |

## Propositions supplémentaires

| # | Idée | Aujourd'hui | Ce que ça apporte | Où |
|---|------|-------------|-------------------|----|
| 11 | Liste des options actives, avec « Tout désactiver » | God mode, invisible ou « pas de policiers » se réactivent au démarrage sans rien afficher | On sait ce qui est actif | `src/settings.rs:8` |
| 12 | Griser les actions indisponibles | Une action refusée par le jeu ne fait souvent rien. La fonction `exists` existe mais n'est jamais appelée. | Moins d'actions qui semblent cassées | `src/vicehook.rs:96` |
| 13 | Afficher le choix en cours | L'opacité, l'heure, la météo ou la gravité choisies ne sont pas marquées | Menu plus clair | `src/context.rs:802` |
| 14 | Téléportation vers des lieux nommés | Marqueur ou positions enregistrées seulement | Aller vite à un endroit connu | `THIRD-PARTY-NOTICES.md` cite une liste de lieux, absente du projet |
| 15 | Répéter la dernière action | Il faut repasser par le menu | Gain de temps sur plusieurs cibles | `src/context.rs:941` |
| 16 | Heure libre | 6 heures au choix | N'importe quelle heure et minute | `src/context.rs:204` |
| 17 | Garder l'ancienne version après une mise à jour | L'ancienne est supprimée au démarrage suivant | Revenir en arrière si la nouvelle plante | `src/bin/launcher.rs:337` |
| 18 | Journal plus lisible | Effacé en entier à 200 Ko, dates en secondes | Comprendre un plantage | `src/log.rs:15` |

## 19. Refonte de l'interface

**Idée :** une vraie bibliothèque graphique, une interface bien structurée, et des cases à cocher partout. Plus de « Figer » avec « Défiger » juste en dessous.

**Aujourd'hui :** tout est dessiné à la main dans `src/overlay.rs` (rectangles, texte, flèches).

### Bibliothèque

| Choix | Pour | Contre |
|-------|------|--------|
| **egui**, dans notre fenêtre transparente | En Rust, cases, curseurs, listes et recherche fournis. Ne touche pas à l'affichage du jeu. | Il faut un rendu par la carte graphique dans une fenêtre transparente, et lui envoyer la souris et le clavier |
| **Dear ImGui** avec `hudhook` | Très utilisé dans les mods, dessiné dans le jeu | S'accroche à DirectX : plus fragile, peut planter après une mise à jour |

**Conseillé :** egui, à valider par un petit essai sur Windows.

### Remplacer les doublons

| Aujourd'hui | Demain |
|-------------|--------|
| Figer / Défiger | Case « Figé » |
| Indestructible / Destructible | Case « Indestructible » |
| Invisible / Visible | Case « Invisible » |
| Passer à travers / Rendre solide | Case « Traversable » |
| Verrouiller / Déverrouiller | Case « Verrouillé » |
| Ouvrir / Fermer (portes, capot, coffre) | Une case par porte |
| Démarrer / Couper le moteur | Case « Moteur allumé » |
| Tuer / Relancer le moteur | Case « Moteur tué » |
| Pneus increvables / normaux | Case « Pneus increvables » |
| Sans gravité / Gravité normale | Case « Sans gravité » |
| Phares allumés / éteints / automatiques | Choix unique à 3 valeurs |
| Opacité 20, 40, 70, 100 % | Curseur |
| Heure, vent, vitesse du jeu | Curseurs |

### Règle importante
Une case doit montrer **l'état réel** de la cible. Le projet sait déjà lire le verrouillage et le moteur tué. Pour le reste (figé, invisible, indestructible), vérifier si le jeu permet de le lire, sinon retenir ce que le menu a changé.

### Structure
- Séparer les actions, l'interface et les échanges avec le jeu (`src/context.rs` mélange les trois).
- Des composants réutilisés partout : case, curseur, choix, liste avec recherche.
- Des onglets ou catégories, et le même style dans le menu et le panneau F2.
- Utilisable à la souris, au clavier et à la manette.

## 20. Menu du ciel

**Idée :** viser le ciel et faire un clic droit ouvre un menu pour la météo, l'heure, etc.

**Aujourd'hui :** viser le ciel n'affiche rien. Le rayon ne touche rien, donc le menu n'a pas de cible (`src/context.rs:352` et `383`). La météo et l'heure ne sont accessibles qu'en visant le sol ou soi-même.

**Contenu du menu**
- Météo : toute la liste (voir « Toutes les météos »).
- Heure : curseur, et case « Figer l'heure ».
- Vent : curseur.
- Gravité : choix.
- Vitesse du jeu : curseur.

**Comment reconnaître le ciel :** le rayon ne touche rien **et** il pointe vers le haut.

**À prévoir :** un bâtiment plus loin que la portée choisie (25 à 300 m) serait pris pour le ciel. Lancer un second rayon très long avant de conclure.

**Faisabilité :** bonne. La météo et l'heure existent déjà dans le menu, il manque la cible « Ciel ».

## Ordre conseillé

1. **Noclip** : un bug gênant à corriger tout de suite.
2. **Refonte de l'interface** : avant les catalogues et la garde-robe, pour ne pas les faire deux fois.
3. **Précision** : la mise en évidence et l'ESP en dépendent.
4. **Mise en évidence de la cible** : elle prépare le dessin utilisé par l'ESP.
5. **Catalogue de voitures** : presque tout existe côté jeu.
6. **Armes** : donner une arme, puis la sauvegarde, puis la personnalisation.
7. **ESP** : vérifier d'abord qu'on peut lister les PNJ et les véhicules.

