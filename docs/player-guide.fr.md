# Guide du joueur

Comment jouer à **Inazuma Eleven Recomp** une fois installé (l'installation : voir le [README](lang/README.fr.md#comment-jouer)). Aussi en [anglais](player-guide.md), en [italien](player-guide.it.md) et en [japonais](player-guide.ja.md).

## Les commandes

Chaque touche et chaque bouton se change dans le launcher (Paramètres › Commandes : clique sur un bouton de la DS dessinée, puis appuie sur la touche ou le bouton de manette à lui donner) ou dans le menu pause du jeu (page Commandes). Les deux lisent et écrivent le même fichier, `ie2firestorm.ini` (`ie2blizzard.ini` pour Tempête de Glace) ; le launcher écrit le fichier de chaque version du jeu. Échap annule l'attente ; une touche déjà prise par une autre action passe à la nouvelle (l'autre action prend la touche remplacée). Le choix **Icônes des boutons** (Auto, Xbox, PlayStation, Nintendo, Clavier) règle aussi les icônes du menu pause.

### Clavier

Les touches sont liées à leur **place** sur le clavier : le tableau donne les lettres d'un clavier français AZERTY ; sur un clavier QWERTY, les mêmes places sont W A S D, Q E et Z X C V. Le launcher et le menu pause affichent les noms de ton clavier.

| DS | Touche (AZERTY) | Même place en QWERTY |
|---|---|---|
| Croix | Z Q S D, ou les flèches | W A S D |
| A | V | V |
| B | C | C |
| X | X | X |
| Y | W | Z |
| L | A | Q |
| R | E | E |
| Start | Entrée | Entrée |
| Select | Maj (gauche ou droite) ou Retour arrière | les mêmes |

Le **clic gauche** de la souris touche l'écran du bas (le stylet).

| Raccourci | Touche |
|---|---|
| Menu pause (réglages, sauvegardes rapides, succès) | Échap |
| Pause sans menu (deux fois vite : fige l'image) | P |
| Avance rapide (maintenir / marche-arrêt) | Tab / F2 |
| A automatique, pour passer les messages (maintenir / marche-arrêt) | F / F3 |
| Retour en arrière (maintenir) | R |
| Sauvegarde rapide : sauver / charger | F5 / F9 |
| Sauvegarde rapide : emplacement précédent / suivant (1 à 5) | F6 / F7 |
| Capture d'écran | F12 |
| Plein écran | F11 |
| Inverser les écrans | F4 |

### Manette

Les boutons suivent leur **position**, comme sur une manette Nintendo : A de la DS = bouton de droite, B = bas, X = haut, Y = gauche. L et R sont les gâchettes hautes, Start et Select les boutons Start et Back, la croix et le stick gauche déplacent. Le **stick droit** déplace un curseur de stylet sur l'écran du bas (clique sur le stick gauche pour maintenir et glisser, sur le stick droit pour une touche brève ; le stick, la vitesse et l'accélération se règlent dans Paramètres › Commandes). La **gâchette droite** fait l'avance rapide (maintenue), la **gâchette gauche** le retour en arrière (maintenue), le bouton Guide (Home) ouvre le menu pause.

## Les régions

Le menu des jeux, en haut, montre une entrée par jeu : *Inazuma Eleven*, et *Inazuma Eleven 2* avec Tempête de Feu et Tempête de Glace côte à côte. Chaque entrée indique la région et la langue de la cartouche que tu as donnée (FR, EU · English, IT…), reconnues d'après le fichier lui-même. « Ajouter une cartouche », en bas du menu (choisir une version qui n’a pas encore de cartouche fait de même), liste les cartouches que prend chaque jeu, puis reconnaît le fichier choisi et le range sous la bonne version : une Firestorm européenne choisie depuis la moitié Tempête de Glace est ajoutée en tant que Firestorm, et le launcher le dit. Si tu as donné un jeu dans deux régions, de petits badges (FR, EU·EN) à côté de son nom passent de l'une à l'autre, dans le menu et sur l'accueil. Le jeu est ensuite préparé sur l’accueil, avec sa progression et un bouton Annuler, exactement comme pour ta première cartouche ; Annuler s’arrête tout de suite et n’ajoute rien. Paramètres › Affichage et Commandes changent toujours la version à laquelle tu joues.

Chaque région d'un jeu est une version à part : la *Tempête de Feu* française (`BEEF`) et la *Firestorm* européenne (`BEEP`) peuvent cohabiter, chacune avec ses réglages, ses sauvegardes, ses mods et ses images. Un petit badge (FR, EU, IT, JP) à côté du nom du jeu indique celle où tu es, dans la barre de titre, sur l'accueil et dans les onglets Sauvegardes, Galerie, Mods et Musique. Les cartouches européennes d'un jeu lisent les sauvegardes les unes des autres (l'onglet Sauvegardes les liste avec leur région) . L'*Inazuma Eleven* japonais (`YEEJ`) est reconnu mais pas encore pris en charge : le launcher le dit et ne le garde pas. L'éditeur de sauvegarde et l'éditeur ne modifient que les régions dont le format est vérifié (les cartouches françaises aujourd'hui) ; les autres sont montrées en lecture seule.

## Sauvegardes et sauvegardes rapides

- **La sauvegarde du jeu** est celle que tu fais dans le jeu, comme sur DS. Elle est dans ton dossier de données (`saves/`) et passe les mises à jour. Le launcher copie tes sauvegardes dans `backups/` avant chaque partie.
- **Une nouvelle partie** sans perdre tes sauvegardes : « Nouvelle partie » sur l'accueil ou dans l'onglet Sauvegardes lance le jeu depuis le début dans un nouveau fichier de sauvegarde ; tes autres sauvegardes restent telles quelles.
- **Les sauvegardes rapides** (F5 / F9, ou le menu pause) figent le jeu à n'importe quel moment. Elles ne marchent qu'avec la version du jeu qui les a faites : après une mise à jour, le jeu dit qu'un emplacement vient « d'une autre version » et tu repars de ta sauvegarde du jeu. C'est un confort, pas ta seule sauvegarde.
- **Dans l'onglet Sauvegardes** : « Dossier des sauvegardes » ouvre le dossier ; « Sauvegardes supprimées » liste les sauvegardes que tu as supprimées (elles sont gardées dans `saves/deleted/`) et en remet une avec son nom et ses succès, jamais à la place d'une autre ; « Sauvegardes rapides » liste les sauvegardes rapides de la version, regroupées par ensemble de mods (chaque ensemble de mods qui change les fichiers du jeu a ses propres emplacements), avec leur image, leur date et leur lieu, et les supprime (pour de bon, après confirmation).
- **Modifier une sauvegarde** (Inazuma Eleven 2) : le bouton à curseurs d'une sauvegarde, dans l'onglet Sauvegardes, change ses points de motivation (« Motivation » dans le menu du jeu), ses points d'amitié (« Amitié »), le nombre de chaque objet (0 à 99 ; les objets d'histoire et les clés sont montrés mais gardés) et le niveau de chaque joueur (1 à 99, l'expérience mise au début de ce niveau). Ferme d'abord le jeu. Une copie de la sauvegarde va dans `backups/` avant chaque modification, et « Restaurer la version précédente » la remet. Les noms et les niveaux demandent le jeu préparé (la cartouche copiée). Les sauvegardes d'Inazuma Eleven 1 ne se modifient pas encore, ni celles d'une région dont le format n'est pas encore vérifié (les cartouches européennes et italienne) : l'éditeur les montre en lecture seule, avec une note.
- **Le retour en arrière** (R maintenu, ou la gâchette gauche à la manette) remonte jusqu'à 30 secondes (menu pause : Général).

## La galerie

L'onglet Galerie montre tes captures (F12 dans le jeu). Avec plusieurs versions, filtre-les par version. Un double clic (ou Entrée, A) en montre une en grand : les flèches, ← → ou LB / RB passent à la précédente et à la suivante. « Copier » (Espace, X) met l'image dans le presse-papiers, pour la coller dans un message ; « Supprimer » la met de côté, et « Supprimées » la remet.

## L'image

Dans le launcher (Réglages › Affichage, pris en compte au prochain lancement) ou dans le menu pause (Échap pendant la partie, page Affichage, appliqué tout de suite) : les deux montrent les mêmes réglages, chacun avec une phrase qui dit ce qu'il fait.

- **Résolution 3D** : nommée par la taille de chaque écran : DS d'origine (256 × 192, ×1), puis 512 × 384 (×2, par défaut), 768 × 576 (×3), 1024 × 768 (×4), 1536 × 1152 (×6), 2048 × 1536 (×8) et 2560 × 1920 (×10), plus un choix **Auto** facultatif qui choisit pendant la partie la plus haute résolution que ton processeur tient à pleine vitesse (jusqu'à ×8). Plus c'est haut, plus c'est net ; au-delà de 1024 × 768, il faut un processeur à plusieurs cœurs. **Si le jeu ralentit, baisse-la d'abord.**
- **3D à 60 i/s** (images intermédiaires, prototype) : la 3D bouge à 60 images par seconde au lieu de 30, avec une image de retard. Seulement au-dessus de DS d'origine.
- **Lissage des textures** : adoucit les pixels des images posées sur la 3D, ce que la DS ne faisait pas. Seulement au-dessus de DS d'origine.
- **Écran large** : Auto (par défaut), 16:9, 21:9 ou Désactivé. Auto choisit d'après la forme de ton écran : 21:9 sur un écran ultra-large, 16:9 sur un écran 16:9 ou 16:10, Désactivé sur un écran 4:3. Activé, la fenêtre est large : un écran en grand, l'autre en petit par-dessus, et la 3D élargie pour la remplir (expérimental, voir les limites plus bas). Déplace le petit écran avec le bouton droit de la souris, change sa taille avec la molette, et double-clique dessus avec le bouton droit pour le remettre à sa place et à sa taille de base. La souris touche tout l'écran du bas élargi.
- **Disposition des écrans** (quand l'écran large est désactivé) : Hybride (l'écran du bas en grand à côté des deux petits), Superposés comme sur la DS, Côte à côte, Un seul écran. F4 échange les deux écrans.
- **Filtre d'écran** : Pixels (pixels carrés et nets), Doux, Net (net et régulier à toute taille) ou LCD (la grille de l'écran de la DS).
- **Moteur de rendu** : Auto est le bon choix. Direct3D 12 et Vulkan ajoutent le **Lissage des contours (anticrénelage)** : SMAA est plus net, FXAA plus léger pour la carte graphique ; et la **Mise à l'échelle (FSR 1)** : agrandit une résolution plus basse jusqu'à ta fenêtre, plus rapide, un peu plus doux.

Le **texte HD** (« Texte HD (police au choix) » dans l'onglet Mods) est un mod livré avec *Inazuma Eleven 2*. Par défaut, il ne remplace rien : son option reste sur « Les lettres du jeu (inchangées) », le texte de la DS tel quel. Pour un texte net, choisis une police dans ses options (menu pause, Réglages › Mods), Atkinson Hyperlegible ou Rubik : le texte du jeu est alors redessiné avec cette police à la résolution de la fenêtre, à la même place, avec une résolution de la 3D au-dessus de ×1. Les lettres que la police n'a pas (kana, kanji) restent comme le jeu les dessine.

### Les limites

- **La 3D est dessinée par le processeur**, pas par la carte graphique, quelle que soit l'API. Son coût grandit avec le carré de la résolution : ×4 dessine 16 fois plus de pixels que ×1, ×8 64 fois plus. Sur le PC du développeur, une image prenait environ 4 ms en ×1 et 11 ms en ×4 (une image a 16,7 ms). Presque 4K (×10) en dessine 100 fois plus.
- **Sur la carte graphique** : le SMAA, le FXAA et le FSR 1 y tournent et coûtent peu, mais seulement avec Vulkan ou Direct3D 12 (le moteur de rendu Auto en prend un quand le PC l'a ; avec Direct3D 11 ou OpenGL, ils restent coupés). Ils ne lissent que la 3D : l'interface et le texte ne changent pas. Le FXAA et le FSR 1 adoucissent aussi les textures en pixel art (visages, maillots) ; le SMAA les touche moins. Le FSR 1 remplace le filtre.
- **Seulement au-dessus de ×1** : le lissage des textures, la 3D à 60 i/s, le texte HD et les textures HD ne font rien en ×1, la résolution de la DS.
- **La 3D en écran large est expérimentale.** Seule la 3D s'élargit ; la 2D (menus, bulles de dialogue, interface, la carte de l'écran du haut) reste en 4:3 au milieu, ses fonds prolongés sur les côtés, et la 2D près des bords peut être coupée ou étirée. Le jeu ne dessine pas ce qu'il croit hors de l'écran : les personnages et les objets au-delà de sa vue 4:3 manquent sur les côtés et apparaissent quand ils y entrent, et le décor peut s'arrêter net (un coin noir dans une rue en 21:9). Les écrans sans 3D restent en 4:3. Les matchs n'ont pas été vérifiés de près : les joueurs hors de la vue 4:3 ne sont pas dessinés. L'image plus large demande aussi plus au processeur (un tiers de 3D en plus en 16:9, trois quarts en plus en 21:9).

## Le fond de l'accueil

Les images du launcher viennent de ta propre cartouche : le menu des jeux montre l'icône de chaque version (celle du menu de la DS), l'accueil une image de fin. Pour mettre ta propre image derrière l'accueil, copie-la dans le dossier `backgrounds` du dossier de données du launcher (Réglages, Dossiers, Données du joueur ; sous Windows `%APPDATA%\IE Recomp\backgrounds`), nommée d'après la version : `ie2firestorm` pour Tempête de Feu, `ie2blizzard` pour Tempête de Glace (les autres régions : `ie2firestorm-en`, `ie2blizzard-en`, `ie1`, `ie1en`, `ie1it`), en `.png`, `.jpg` ou `.webp` (par exemple `%APPDATA%\IE Recomp\backgrounds\ie2blizzard.webp`). Elle s'affiche au prochain démarrage du launcher, ou quand tu changes de version. Supprime le fichier pour retrouver l'image de fin. L'image reste sur ton PC.

## Discord

Avec l'application Discord ouverte sur le même PC, ton profil peut montrer que tu joues : le chapitre, le niveau de ton équipe, où tu es (la région, comme Tokyo, et le lieu), si tu explores, si tu es en match (avec le score) ou si tu regardes une cinématique. Rien ne part sur Internet en dehors de ce que Discord affiche. C'est toujours actif ; sans l'application Discord ouverte, rien ne s'affiche.

## Les mods

L'onglet Mods installe des mods (« Installer un mod », ou glisse un dossier ou un `.zip` sur la fenêtre), les active, les coupe et les range ; un mod installé commence désactivé. Les options d'un mod, quand il en a, sont dans le menu pause du jeu (Réglages › Mods). Les mods fournis avec le jeu (comme le texte HD) sont marqués « Fourni avec le jeu » : on peut les couper, pas les désinstaller, et le launcher remet leur dossier s'il est supprimé. Pour en faire un, [ton premier mod en 5 minutes](https://github.com/NassCT/ie-recomp-engine/blob/main/docs/modding/MODS.md#your-first-mod-in-5-minutes) (en anglais) va d'un dossier vide à un mod installé et vérifié.

Les mods activés sont numérotés dans leur ordre de chargement : quand deux mods remplacent le même fichier, le jeu prend le dernier. Les deux affichent alors « Conflit », et la page du mod liste les fichiers et dit de quel mod la version est utilisée ; « Avant » et « Après » changent l'ordre. « Désinstallés » remet un mod que tu as désinstallé (ou l'ancienne version remplacée par une mise à jour), désactivé.

Une traduction du texte du jeu est aussi un mod : une fois installée, choisissez-la dans Paramètres, Langue, « Texte du jeu » (une traduction à la fois).

## L'éditeur

L'onglet Éditeur modifie les joueurs (noms, surnom dans la recherche de joueurs, poste, élément, PV, PT, statistiques, supertechniques), les supertechniques (PT, puissance, élément) les équipes (nom, capitaine, formation, tenues, crampons et gants, joueurs et numéros), l'adversaire de chaque match de l'histoire, les objets (prix, ce que rend une boisson ou un aliment) et ce que vend chaque boutique, à partir de votre propre cartouche ; préparez d'abord le jeu. « Enregistrer » garde vos changements comme le mod « Editor » et l'active : désactivez-le dans l'onglet Mods pour retrouver le jeu d'origine. Le mod ne contient que vos changements, vous pouvez donc le partager. Les changements apparaissent au prochain lancement du jeu. Pour l'instant l'éditeur modifie les cartouches françaises ; pour les autres régions, il indique qu'il ne connaît pas encore leurs tables.

## Les réglages du launcher

Paramètres › Launcher choisit ce que fait le launcher quand le jeu démarre : rester ouvert, se réduire (il revient quand le jeu se ferme) ou se fermer. On y coupe aussi la recherche automatique des mises à jour (le launcher ne cherche alors que quand tu le demandes, dans Nouveautés ou Paramètres › Mises à jour). « Préparer à nouveau » reconstruit le jeu préparé depuis la copie de ta cartouche, comme la première fois, si le jeu se comporte bizarrement : sauvegardes, mods et réglages restent tels quels. Paramètres › Crédits liste les projets sur lesquels IE Recomp repose et leurs licences.

## Sur Linux

> Testé sur Fedora (KDE).

Le launcher marche sur les PC 64 bits (x86-64). Il est construit sur Ubuntu 22.04, donc il marche aussi sur des systèmes plus anciens et sur le Steam Deck (SteamOS).

1. **Télécharger** : sur la [page des versions](https://github.com/NassCT/ie-recomp/releases/latest), prends `IE-Recomp-X.Y.Z-Linux-x64.AppImage` (un seul fichier) ou `IE-Recomp-X.Y.Z-Linux-x64.tar.xz` (la même chose en dossier). Les deux contiennent le kit du jeu.
2. **Lancer** : rends l'AppImage exécutable (gestionnaire de fichiers : Propriétés › Permissions › « Autoriser l'exécution du fichier comme un programme », ou `chmod +x IE-Recomp-*.AppImage` dans un terminal), puis ouvre-la. Le tar.xz : décompresse-le où tu veux et lance `AppRun`.
3. **Le compilateur C++** : le jeu se prépare sur ton ordinateur avec le compilateur C++ du système (`c++`, installé avec g++) ; SDL3 est dans le kit du jeu, rien d'autre n'est nécessaire. S'il manque, le launcher le dit : installe-le, puis « Réessayer ». Fedora : `sudo dnf install gcc-c++` ; Debian, Ubuntu, Mint : `sudo apt install g++` ; Arch : `sudo pacman -S gcc`.
4. **Mises à jour** : les fichiers Linux sont portables, ils ne se mettent donc jamais à jour tout seuls (Paramètres › Mises à jour a un bouton vers la page des versions). Télécharge la nouvelle version et lance-la à la place de l'ancienne : tes sauvegardes et tes réglages restent.

Si l'AppImage ne s'ouvre pas et dit « No suitable fusermount binary found », installe FUSE 3 (le paquet `fuse3` de ta distribution), ou prends le tar.xz, qui n'a pas besoin de FUSE.

Tes sauvegardes, réglages, mods et journaux, la copie de la cartouche et le jeu préparé sont dans `~/.local/share/ie-recomp`, les captures dans le dossier `IE Recomp` de ton dossier Images (`~/Images/IE Recomp`). La présence Discord marche avec l'appli Discord, aussi dans ses versions Flatpak et Snap.

## Sur Mac

> Testé sur un MacBook Air M1 (Apple silicon). Les Mac Intel n'ont pas encore été essayés, mais devraient marcher.

Le launcher marche sur les Mac Apple silicon (M1 et suivants) et Intel, avec macOS 11 (Big Sur) ou plus récent.

1. **Installer** : ouvre `IE-Recomp-Launcher-X.Y.Z-macOS-universal.dmg` (page des versions), puis glisse **Inazuma Eleven Recomp** sur le dossier **Applications**.
2. **Premier lancement** : l'appli n'est pas signée par Apple, donc macOS la bloque la première fois (« Apple n'a pas pu vérifier… »). Clique sur **Terminé**, ouvre **Réglages Système › Confidentialité et sécurité**, descends jusqu'au message sur Inazuma Eleven Recomp et clique sur **Ouvrir quand même**, puis confirme avec ton mot de passe. Sur macOS 14 et avant, un clic droit sur l'appli, puis **Ouvrir**, suffit aussi. Ensuite, elle s'ouvre normalement.
3. **Le compilateur d'Apple** : le jeu se prépare sur ton Mac avec les « outils de ligne de commande » d'Apple (gratuits, environ 1 Go). S'ils manquent, macOS ouvre lui-même une fenêtre pour les installer : clique sur **Installer**, attends la fin, puis « Réessayer » dans le launcher. Tu peux aussi les installer d'avance : dans Terminal, tape `xcode-select --install`.
4. **Mises à jour** : le jeu se met à jour comme ailleurs. Pour le launcher, « Mettre à jour » télécharge la nouvelle image disque et l'ouvre : glisse l'appli sur Applications et remplace l'ancienne.

Si macOS dit que l'appli « est endommagée », c'est le même blocage : dans Terminal, `xattr -dr com.apple.quarantine "/Applications/Inazuma Eleven Recomp.app"`, puis rouvre-la.

Tes sauvegardes et tes réglages sont dans `~/Library/Application Support/IE Recomp`, les captures dans `Images/IE Recomp`. Sur un Mac, une sauvegarde rapide ne sert que pendant la partie en cours : sauvegarde dans le jeu avant de quitter.

## En cas de problème

| Problème | Que faire |
|---|---|
| Windows dit « Windows a protégé votre ordinateur » | L'installateur n'est pas signé. Clique sur « Informations complémentaires », puis « Exécuter quand même ». |
| La cartouche est refusée | IE Recomp prend les cartouches listées dans le [README](lang/README.fr.md#comment-jouer) (`.nds`) : *Inazuma Eleven 2* française ou européenne, *Inazuma Eleven* française, européenne ou italienne (la japonaise est reconnue, pas encore prise en charge). Le launcher dit quel jeu et quelle région il a reconnus. Un fichier modifié ou abîmé est refusé. |
| « Attend son kit du jeu » | La cartouche est reconnue et gardée, mais le kit du jeu ne construit pas encore sa région. Tes autres versions restent jouables ; le launcher construit celle-ci tout seul dès qu'une mise à jour l'apporte. |
| La préparation échoue | Clique sur « Réessayer ». Le bouton « Journal » ouvre `logs/` : envoie `preparation.log` avec ton signalement. |
| Le jeu est lent | Baisse la résolution de la 3D (menu pause, Affichage), coupe la 3D à 60 i/s, ferme les autres programmes. |
| Pas de son | Vérifie le volume (menu pause : Son) et la sortie son de Windows. |
| Une sauvegarde rapide ne se charge plus après une mise à jour | Normal : elle appartient à une version. Charge ta sauvegarde du jeu. |
| Linux : l'AppImage ne s'ouvre pas | Rends-la exécutable (« Autoriser l'exécution du fichier comme un programme », ou `chmod +x`). Si elle dit « No suitable fusermount binary found », installe le paquet `fuse3` ou prends le tar.xz. |
| Linux : pas de compilateur C++ | Installe g++ ([Sur Linux](#sur-linux), étape 3), puis « Réessayer ». |
| Le jeu ne démarre pas du tout | Dans le launcher, Paramètres, Dossiers, Journaux ouvre le dossier des journaux : il a un fichier par session. Envoie le dernier avec ton signalement. Si ça continue, essaie Paramètres, Launcher, « Préparer à nouveau ». |

**Signaler un bug** : « Signaler un bug », en bas à droite du launcher (ou Paramètres › Avancé), envoie un titre, ce qui s'est passé, jusqu'à 3 captures (glissées, collées ou choisies) et le dernier journal du jeu au forum des bugs du serveur Discord ; le jeu, les versions et le système sont remplis pour toi. S'il ne part pas, « Enregistrer le rapport » fait un .zip à poster toi-même sur Discord. Si on te le demande sur Discord, active le **Mode diagnostic** (Paramètres › Avancé) et joue jusqu'à ce que le bug revienne : le jeu écrit alors des journaux détaillés. Paramètres › Avancé › Journaux du jeu montre les journaux (les 10 derniers par jeu) pour les copier, les enregistrer ou les joindre à un rapport. **N'envoie jamais ta cartouche ni une copie du jeu.**

## Crédits

- Le moteur de recompilation est parti de [ie3ogre-nds-recomp](https://github.com/matheus2x/ie3ogre-nds-recomp) de matheus2x (licence MIT).
- [SDL 3](https://libsdl.org) (licence zlib), [Dear ImGui](https://github.com/ocornut/imgui) (MIT), [ds-decomp](https://github.com/AetiasHax/ds-decomp) (`dsd`), AMD FidelityFX FSR 1, SMAA, les polices Kanit et Barlow Semi Condensed (SIL Open Font Licence), [Tauri](https://tauri.app) et React pour le launcher. Les licences complètes sont dans le dossier `licenses/` du kit du jeu ; le launcher liste chaque bibliothèque qu’il embarque, avec sa licence, dans Paramètres › Crédits.
- *Inazuma Eleven* est une série de LEVEL-5. IE Recomp est un projet de fans non officiel, sans lien avec LEVEL-5 ni Nintendo. Il ne fournit aucune donnée du jeu : il faut ta propre cartouche.
