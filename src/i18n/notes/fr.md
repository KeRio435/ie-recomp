# Notes de version pour les joueurs

Traduction de en.md : mêmes versions, mêmes entrées, mêmes titres de section (traduits).

## 0.1.33

### Ajouts
- **Cinq nouvelles cartouches** : Inazuma Eleven (Espagne), Inazuma Eleven 2 Tempesta di Fuoco et Bufera di Neve (Italie), et Inazuma Eleven 2 Tormenta de Fuego et Ventisca Eterna (Espagne) se jouent maintenant, chacune avec son mod de texte HD.
- **Inazuma Eleven (Japon) en aperçu** : la cartouche japonaise se joue maintenant. Elle reste marquée « Aperçu » le temps d'être testée davantage ; ses sauvegardes s'affichent mais ne se modifient pas encore.
- **Inazuma Eleven 3 (3DS) en route** : ta cartouche est reconnue et s'affiche en aperçu ; le jeu arrive bientôt dans sa propre version.
- **Espagnol et allemand** : le launcher et le menu pause existent aussi en espagnol et en allemand, soit six langues en tout.
- **Écran du bas dans une deuxième fenêtre** : le réglage « Deuxième fenêtre » ouvre l'écran du bas dans sa propre fenêtre, à poser sur un autre moniteur. F4 inverse les deux écrans.
- **Limite à 30 i/s** : le jeu affiche une image sur deux pendant que le jeu, le son et les commandes gardent toute leur vitesse. Pratique avec les outils de génération d'images comme Lossless Scaling.
- **Écran large 16:10** : un nouveau choix à côté de 16:9 et 21:9. Auto le prend sur les écrans de cette forme, comme le Steam Deck.
- **Test de performance** : un bouton de la page Affichage du menu pause mesure les résolutions 3D de ×1 à ×4 pendant environ une minute et conseille la plus haute que ton PC tient sans ralentir.
- **Schéma des commandes** : la page Commandes du menu pause montre une DS. Clique sur un de ses boutons, puis appuie sur la touche ou le bouton à lui donner.
- **Succès dans RecompLauncher** : le jeu envoie maintenant ses succès à RecompLauncher.
- **Discord pour Inazuma Eleven** : sur toutes les cartouches d'Inazuma Eleven, Discord montre où tu es, ton match et son score en direct, comme pour Inazuma Eleven 2.
- **Éditeur de sauvegarde pour Inazuma Eleven** : les sauvegardes européennes d'Inazuma Eleven se modifient aussi : points, objets, niveaux et réglages.
- **Techniques dans l'éditeur de sauvegarde** : change les six techniques apprises par chaque joueur, dans Inazuma Eleven et Inazuma Eleven 2.
- **L'éditeur du jeu sur plus de cartouches** : les cartouches anglaises, italiennes et espagnoles d'Inazuma Eleven et d'Inazuma Eleven 2 ont maintenant l'éditeur du jeu.
- **Sauvegardes modifiées et importées marquées** : une sauvegarde changée dans l'éditeur affiche « Modifiée », une sauvegarde importée « Importée ». La marque reste pour toujours, même après la restauration d'une copie de sécurité.
- **Le Mac dans RecompLauncher et Quiver** : ces catalogues peuvent maintenant installer le jeu sur Mac.
- **Image plus nette sur Mac** : FXAA, SMAA et AMD FSR 1 marchent maintenant aussi sur Mac.
- **Petits écrans** : le launcher s'adapte aux écrans jusqu'à 1024 × 640, PC portables de jeu compris.
- **Signaler un bug** : la fenêtre dit maintenant que les rapports sont publics dans le salon #bugs du Discord, et que ton nom d'utilisateur est masqué dans les journaux envoyés.

### Changé
- **Des paramètres plus simples** : huit pages au lieu de treize, rien de demandé deux fois, et les réglages d’image rarement utilisés repliés. Les copies de sécurité comprennent maintenant toujours les sauvegardes rapides, dans la place que tu choisis. Le texte et les boutons grandissent avec la fenêtre.
- **Titres des cartouches** : chaque jeu montre en grand le titre d'origine de sa cartouche, avec en petit dessous le nom de cette édition dans ta langue quand il est différent. L'étiquette région · langue est toujours exacte, Ctrl K trouve les deux noms, et changer de région ne fait jamais passer de Tempête de Feu à Tempête de Glace.
- **Un écran large plus large** : les personnages en 3D sur les côtés de l'image ne disparaissent plus trop tôt, et les cartouches européennes d'Inazuma Eleven ont l'écran tactile élargi et le sac dans les bandes de côté.
- **3D plus rapide en haute résolution** : dès la 3D ×2, la 3D est dessinée sur jusqu'à quatre cœurs du processeur ; environ 2,6 fois plus vite en ×4.
- **Un launcher plus léger** : il ne lit que les parties de la cartouche dont il a besoin et retient ce qu'il a trouvé, et les longues tâches ne figent plus sa fenêtre.
- **Premier démarrage en anglais** : le launcher s'ouvre en anglais jusqu'à ce que tu choisisses ta langue dans les Paramètres.
- **Fonds tirés de ta cartouche** : le launcher n'a plus de fonds intégrés ; il prend une image de ta cartouche, ou ta propre image.
- **Plus simple au clavier et à la manette** : la galerie zoome et se parcourt avec les flèches, les mods se réordonnent au clavier et montrent mieux leurs conflits, et la page des succès affiche tes points.
- **Imports de sauvegardes vérifiés** : une sauvegarde vide, abîmée ou d'un autre jeu est refusée. Les sauvegardes de DeSmuME (.dsv) et de cartes flash sont acceptées.
- **Sauvegardes de chaque version** : les sauvegardes de la cartouche jouée viennent en premier. Celles faites avec une autre cartouche (autre région, ou Tempête de Feu sous Tempête de Glace) sont rangées dans « Autres versions » et ne se lancent qu’après un avertissement, avec un bouton « Jouer quand même ». L’import d’une sauvegarde d’un autre jeu nomme sa version exacte. L’import d’une telle sauvegarde demande aussi, avec « Importer quand même ». Les deux questions ont une case « Ne plus afficher ce message » ; Paramètres › Avancé remet la question.
- **Réglages pour tous les jeux, ou pour un jeu** : tes préférences (commandes, icônes des boutons, langue, volume, plein écran, synchro verticale, écran large, filtre d’écran, taille de la fenêtre) sont maintenant les mêmes dans tous les jeux. Ce qui dépend de ton PC ou du jeu (résolution 3D, anticrénelage, FSR, lissage des textures, images intermédiaires, moteur de rendu, limite d’images, disposition des écrans) est gardé par jeu, pareil dans toutes ses versions, pour qu’un jeu plus gourmand garde une 3D plus basse. Chaque réglage le dit : « Tous les jeux » ou le nom du jeu.

### Corrigé
- **Éditeur du jeu et techniques** : la note « il change le jeu pour toutes les sauvegardes » est maintenant en haut de la page, et les techniques d’un joueur y sont celles qu’il apprend en montant de niveau. Pour changer celles qu’il connaît déjà dans ta sauvegarde, un bouton ouvre l’éditeur de sauvegarde sur ce joueur.
- **Étiquettes de région** comme « Tormenta de Fuego · ES » : elles ne sont plus coupées dans la liste des sauvegardes et le menu des sauvegardes.
- **Choix de la cartouche** : passer vite d'une cartouche à l'autre, par exemple Tempête de Feu → Tempête de Glace → Tempête de Feu, finissait parfois sur la mauvaise. La cartouche choisie est maintenant toujours celle affichée et lancée.
- **Clics dans le son** quand le jeu rattrapait son retard après un moment chargé, et retard du son plus long au démarrage.
- **Trait fin à côté des boîtes de dialogue** en écran large.
- **Menu pause à la manette** : B revient à la liste des pages au lieu de fermer le menu ; un second appui reprend la partie.
- **Faux « fichier manquant »** dans la page Dépanner de RecompLauncher.
- **Noms accentués dans les sauvegardes** : les noms avec des lettres comme ñ, é ou ü des sauvegardes européennes s'affichent correctement.
- **Importer une sauvegarde d'émulateur** : la fenêtre d'import montre aussi les sauvegardes .dsv (DeSmuME) ; avant, seuls les fichiers .sav pouvaient être choisis.
- **Dossiers avec accents** (Windows) : le jeu marche quand le nom de son dossier contient des lettres accentuées ou japonaises.
- **Écrans de 120 à 240 Hz** : l'image reste fluide, sans déchirure.
- **Journaux exportés** : ton nom d'utilisateur est maintenant masqué aussi dans les chemins des journaux du jeu exportés.
- **Journal du jeu qui pouvait remplir le disque** quand quelque chose tournait mal dans le jeu.
- **Fichiers de réglages** écrits sans risque : fermer le jeu pendant un enregistrement ne laisse plus un fichier abîmé.
- **Fenêtres les unes sur les autres** : Échap et B ne ferment que la fenêtre du dessus, et les raccourcis n'agissent plus sur la page derrière.
- **Éditeur du jeu** : les longues listes montrent toutes les lignes, pas seulement les 300 premières.
- **Nombreuses corrections de stabilité** dans le jeu et le launcher : mémoire, son, tâches de fond et image.

## 0.1.32

### Ajouts
- **Noms des techniques en HD** : avec une police HD choisie dans le mod « Texte HD », le nom affiché au-dessus de l'animation 3D d'une technique en match est dessiné net, à la résolution de la 3D, comme le reste du texte.
- **Réglages du jeu sur RecompLauncher et Quiver** : la page du jeu dans ces catalogues montre maintenant ses réglages les plus utiles.
- **macOS** : un launcher pour Mac (macOS 11 ou plus récent), testé sur Apple silicon ; les Mac Intel devraient marcher aussi. Le guide du joueur explique le premier lancement.
- **Linux testé** : les fichiers Linux ne sont plus en bêta : testés sur Fedora.
- **Guide Linux** : le guide du joueur a une partie Linux : quel fichier télécharger, comment le lancer et le compilateur à installer.
- **Résolution 3D automatique** : un nouveau choix « Auto » monte ou baisse la résolution de la 3D selon ce que ton PC tient sans ralentir. ×2 reste le réglage par défaut.

### Changé
- **Inazuma Eleven n'est plus en aperçu** : toute son histoire a été jouée jusqu'au générique.
- **Versions européennes et italienne testées** : Inazuma Eleven 2 Tempête de Feu et Tempête de Glace (Europe) et Inazuma Eleven (Europe, Italie) ont été vérifiés : chargement d'une sauvegarde, balade, menus, sauvegarde.
- **Un jeu plus léger** : avec les lettres du jeu (le réglage de base), le jeu demande un peu moins au processeur.
- **Un nom plus clair pour le mod de texte HD** : « Texte HD (police au choix) ». Par défaut il ne change rien ; choisis une police dans ses options pour redessiner le texte.
- **Chaque version a ses mods intégrés** : Inazuma Eleven 2 européen reçoit lui aussi son mod de texte HD.
- **Cartes des sauvegardes rapides** du menu pause aux coins légèrement arrondis.

### Corrigé
- **Ralentissements en haute résolution 3D** : quand le PC ne suit plus (3D ×4 et au-delà), quelques images ne sont pas affichées pour que le jeu et le son gardent leur vitesse.
- **Petits sauts dans le son** : après un tout petit manque, jusqu'à 55 ms de silence étaient ajoutées ; seul le vrai manque est comblé maintenant.
- **Écran large** : le stylet marche dans les bandes de côté (cartouches françaises et européennes) ; le sac posé à droite revient dans l'image quand l'écran large est coupé ; un appui en dehors de l'image ne touche plus rien.
- **Plantage en chargeant une sauvegarde rapide en 3D ×2 ou plus**.
- **Le jeu pouvait se bloquer après un plantage** au lieu de se fermer avec son rapport.
- **Données du jeu illisibles** : le jeu le dit maintenant au lieu de se fermer sans rien dire.
- **Fichier de réglages enregistré avec le Bloc-notes** : une marque invisible au début du fichier faisait sauter sa première ligne.
- **Linux : fenêtre grise** quelques secondes après le démarrage du launcher (Fedora, Arch, SteamOS).
- **Ton choix de police HD est gardé** malgré le nouveau nom du mod.
- **Menu pause à la manette** : la croix parcourt maintenant les réglages, gauche et droite les changent, et les boutons de validation et de retour marchent.
- **3D qui alternait entre nette et pixelisée** en 3D ×2 et plus quand le PC était chargé.
- **Images intermédiaires** (3D plus fluide) : elles se mettent en pause d'elles-mêmes quand le PC n'arrive pas à suivre, au lieu de ralentir le jeu.
- **Fins traits sombres au sol** le long des bords du sol en 3D à haute résolution (terrain de la rivière et ailleurs).
- **Écran large : marcher au stylet** ne fait plus repartir dans l'autre sens quand le stylet dépasse l'image 4:3.
- **Contours fins inclinés** en pointillés dans le menu pause et le launcher sur certains écrans (surtout sous Linux).
- **Linux : erreurs de clavier dans le journal du jeu** : le jeu démarre maintenant avec les bibliothèques de ton système, pas celles du launcher.
- **Redémarrer depuis le menu pause** : la musique du launcher ne repart plus pendant la partie, et le journal du jeu continue après le redémarrage.
- **Menu pause à la manette** : la flèche droite depuis la liste des pages revient toujours dans la page, et la surbrillance jaune est tracée sans coupure.
- **Linux : l'onglet sélectionné** a de nouveau son contour clair tout autour.
- **Les messages en bas du launcher** (« … est prêt ») disparaissent de nouveau après quelques secondes au lieu de rester sur la barre des raccourcis.

## 0.1.31

### Ajouts
- **Défilement fluide** : le nouveau réglage Synchro verticale (Paramètres › Affichage, Auto par défaut) empêche l'image de saccader ou de se déchirer en défilant en plein écran.
- **L'écran large en un seul réglage** : Paramètres › Affichage n'a plus qu'un choix Écran large, Auto, 16:9, 21:9 ou Désactivé, qui élargit la fenêtre et la 3D ensemble, comme dans le menu pause ; Auto choisit d'après la forme de ton écran.
- **L'écran tactile à la manette** : Paramètres › Commandes règle le curseur de stylet de la manette : le stick qui le déplace, sa vitesse, son accélération et les boutons qui touchent.
- **Toutes les régions de votre cartouche** : Inazuma Eleven 2 Firestorm et Blizzard européens, et Inazuma Eleven européen et italien sont maintenant reconnus et gardés, chacun comme une version à part à côté des versions françaises. Ils deviennent jouables dès que le kit du jeu construit leur région ; le menu du jeu indique quand l'un d'eux attend. Inazuma Eleven japonais est reconnu, mais pas encore pris en charge.
- **Badges de région** : un petit badge FR, EU, IT ou JP à côté du nom du jeu indique la cartouche à laquelle vous jouez, sur l'accueil, dans les sauvegardes, la galerie, les mods, la musique et la recherche.
- **Italien et japonais** : le launcher parle aussi italien et japonais, et démarre dans la langue de votre système quand c'est l'anglais, le français, l'italien ou le japonais.
- **Ce qui change entre Tempête de Feu et Tempête de Glace** : le (i) à côté du nom du jeu liste maintenant les joueurs, supertechniques, adversaires et maillots propres à chaque version, et garde les différences de l'histoire derrière un bouton « Afficher les spoilers ».
- **Signaler un bug depuis le launcher** : « Signaler un bug » (en bas à droite, ou Paramètres › Avancé) envoie un titre, une description, jusqu'à 3 captures et le dernier journal du jeu au forum des bugs du serveur Discord, avec le jeu, les versions et le système déjà remplis. S'il ne part pas, enregistre-le en .zip pour le poster toi-même.
- **Mode diagnostic et journaux du jeu** (Paramètres › Avancé) : chaque partie garde son journal (les 10 dernières par jeu), à lire, copier, enregistrer ou joindre à un rapport ; avec le mode diagnostic, le jeu écrit des journaux détaillés qui aident à trouver un bug.

### Changé
- **Nouveaux réglages par défaut** : une nouvelle installation démarre en anglais, en plein écran et avec l'écran large sur Auto, et les copies de sécurité gardent jusqu'à 250 Mo, sauvegardes rapides comprises. Les copies de sécurité encore à l'ancien défaut de 100 Mo passent une fois à 250 Mo ; les autres réglages que tu as déjà choisis sont gardés.
- **Retour en arrière à la manette** : maintenir L2 revient en arrière, maintenir R2 accélère toujours (Paramètres › Commandes).
- **Discord toujours actif** : ton profil Discord montre que tu joues dès que l'application Discord est ouverte ; l'interrupteur de Paramètres › À propos disparaît.
- **Une entrée par jeu** : le menu des jeux revient à une entrée par jeu, Inazuma Eleven et Inazuma Eleven 2 (Tempête de Feu | Tempête de Glace), avec la région et la langue de la cartouche que tu as donnée. « Ajouter une cartouche » liste les régions compatibles, reconnaît le fichier et le range tout seul sous la bonne version ; un jeu que tu as dans deux régions a un petit sélecteur FR / EU·EN.
- **La résolution 3D par sa taille** : les choix donnent maintenant la taille de chaque écran, de DS d'origine (256 × 192) à 2560 × 1920, avec le multiple en petit, au lieu de noms comme 720p qui veulent dire autre chose pour les vidéos.
- **Éditeurs sur les cartouches vérifiées seulement** : l'éditeur de sauvegarde et l'éditeur modifient les cartouches françaises ; pour les autres régions, ils montrent les données en lecture seule tant que leur format n'est pas vérifié.

### Corrigé
- **Ajouter une cartouche depuis le menu des jeux** : une fois le fichier choisi, la préparation du jeu s’affiche sur l’accueil avec sa progression, comme pour ta première cartouche, au lieu de tourner sans rien montrer derrière une erreur ; Annuler marche à chaque étape et ne laisse aucune copie à moitié faite ; le launcher ne demande plus de fermer un jeu déjà fermé ; et le menu des jeux n’a plus qu’un seul « Ajouter une cartouche ».
- **Une fenêtre plus grande et un accueil plus clair** : le launcher s’ouvre en plus grand (environ les trois quarts de l’écran), la barre des raccourcis en bas ne laisse plus passer le texte, la page d’accueil tient sans défiler (la liste des cartouches acceptées s’ouvre sur demande), et avant ta première cartouche le menu des jeux affiche « Aucun jeu » au lieu de nommer un jeu.
- **Sauvegardes rapides avec des mods** : la liste des sauvegardes rapides nomme maintenant les mods de chaque ensemble d'emplacements, et les mêmes mods retrouvent leurs sauvegardes rapides après un nouvel enregistrement dans l'éditeur ou un mod remis sous un autre nom.

## 0.1.30

### Ajouts
- **Inazuma Eleven 1** : votre cartouche française d'Inazuma Eleven est maintenant reconnue et préparée comme IE2. Choisissez-la dans le menu du jeu en haut ; elle a ses sauvegardes, réglages, mods, images et son éditeur. Elle demande le kit du jeu 0.1.60, que le launcher télécharge tout seul.
- **Navigation au clavier et à la manette** : les flèches ou la croix passent d'un bouton à l'autre, Entrée (A) appuie, Échap (B) ferme, Q / E (LB / RB) changent d'onglet, comme l'indiquent les aides en bas de l'écran.
- **Galerie : grande vue et suppression** : un double clic (ou Entrée, A) montre une capture en grand, et Suppr (Y) la met de côté après confirmation.
- **Éditeur : plus de réglages des matchs** : le niveau de l'adversaire, le terrain, la règle, la musique, la mi-temps de départ, l'écran « VS », et si l'adversaire garde les joueurs que vous avez recrutés.
- **Éditeur : prix du recrutement** : la page d'un joueur montre et change le niveau auquel il arrive et son coût en points d'amitié.

### Changé
- **Chaque réglage du jeu à un seul endroit** : l'affichage, le son, l'avance rapide, le retour en arrière et les notifications des succès se règlent maintenant seulement dans le menu pause du jeu, qui les applique tout de suite. Le launcher garde la langue, les icônes des boutons, les copies de sécurité, les mises à jour, les dossiers et Discord.
- **Sauvegardes et mods par jeu** : les sauvegardes et mods d'IE1 n'apparaissent que sous IE1, ceux d'IE2 que sous IE2.

### Corrigé
- **Sauvegardes d'autres régions** : une sauvegarde faite par une cartouche espagnole, européenne ou autre apparaît maintenant sous les deux versions d'IE2, avec une petite étiquette qui nomme sa cartouche.
- **Manette Xbox en Bluetooth** : elle affiche maintenant les boutons Xbox au lieu de ceux de PlayStation.
- **Boutons qui ne faisaient rien** : ils sont retirés, et le bouton de sauvegarde au-dessus des succès ouvre la liste des sauvegardes.

## 0.1.29

### Ajouts
- **Inazuma Eleven 2 Tempête de Glace** : la cartouche française de Tempête de Glace est maintenant reconnue et préparée comme celle de Tempête de Feu. Choisissez la version dans le menu du jeu en haut ; chacune a ses sauvegardes, ses réglages, ses mods et ses images. Tempête de Glace demande le kit du jeu 0.1.59, que le launcher télécharge tout seul.
- **Un fond pour chaque version** : l'accueil montre une illustration de feu pour Tempête de Feu et de glace pour Tempête de Glace. Votre propre image dans le dossier backgrounds passe toujours avant.
- **L'icône de chaque version** : le menu du jeu et la barre du haut montrent l'icône de chaque cartouche, celle que la DS affiche dans son menu.
- **La musique dans le launcher** : le thème principal, l'opening et le générique de fin du jeu, lus dans votre cartouche, avec un petit lecteur (aléatoire, boucle, file d'attente, volume). Elle se tait pendant que le jeu tourne.
- **Bouton Discord** : un nouveau bouton dans la barre du haut ouvre le serveur IE Recomp.

### Changé
- **Présence Discord** : dans le launcher, vos amis voient deux boutons sous votre statut, « Discord » (le serveur IE Recomp) et « Obtenir IE Recomp » (la page de téléchargement). En jeu, ils peuvent demander à rejoindre et vous pouvez les inviter depuis une conversation ; le multijoueur lui-même viendra plus tard.
- **Noms de fichiers d'après le nom anglais de chaque version** : les fichiers de Tempête de Feu s'appellent maintenant ie2firestorm, ceux de Tempête de Glace ie2blizzard. Vos sauvegardes, réglages et sauvegardes rapides sont renommés tout seuls au démarrage.
- **Barres de défilement au style du launcher** : fines et arrondies, partout où quelque chose défile.
- **La recherche de mises à jour montre qu'elle a marché** : Paramètres › Mises à jour › Vérifier affiche « Vérification… », puis l'heure de la vérification.
- **Mise à jour depuis un ancien launcher** : un launcher en version 0.1.27 ou plus ancienne ne peut plus se mettre à jour seul ; téléchargez une fois le nouveau depuis la page des versions.

### Corrigé
- **Cartouche de la mauvaise version** : une cartouche de Tempête de Feu donnée pour Tempête de Glace, ou l'inverse, est refusée avant toute copie, avec un message qui nomme les deux versions.
- **« IE RECOMP » sur une ligne** : le logo de la barre du haut ne passe plus sur deux lignes quand la fenêtre est étroite.
- **Sauvegardes rapides et mods** : avec le kit du jeu 0.1.59, chaque ensemble de mods garde ses propres emplacements de sauvegarde rapide : activer ou désactiver des mods ne les écrase plus. Les copies de sécurité automatiques les incluent aussi.

## 0.1.28

### Changé
- **Noms de fichiers plus clairs** : les téléchargements s'appellent maintenant IE-Recomp-Launcher-0.1.28-Windows-x64-Setup.exe (l'installateur), IE-Recomp-Launcher-0.1.28-Windows-x64-Portable.exe (le launcher seul) et IE-Recomp-Launcher-0.1.28-SHA256.txt (les sommes de contrôle). Les mises à jour trouvent les nouveaux noms comme les anciens.
- **Nouveau nom du dépôt** : la page du launcher est maintenant github.com/NassCT/ie-recomp. L'ancienne adresse y mène toujours.

### Corrigé
- **Plus de menu du navigateur** : le clic droit n'ouvre plus le menu d'un navigateur web (Retour, Actualiser, Imprimer…), et les raccourcis du navigateur (Ctrl+R, F5, Ctrl+P, zoom) ne font plus rien. Les champs de texte gardent couper, copier, coller.

## 0.1.27

### Ajouts
- **Versions précédentes** : la fenêtre Nouveautés liste maintenant toutes les versions publiées du jeu et du launcher ; choisissez-en une pour lire ses notes.

## 0.1.26

### Ajouts
- **Surnoms** : dans l'onglet Joueurs de l'Éditeur, changez le surnom affiché par la recherche de joueurs du jeu.

### Corrigé
- **Joueurs renommés dans la recherche** : un joueur renommé dans l'Éditeur porte maintenant aussi son nouveau nom dans la recherche de joueurs du jeu, avec le même élément et le même poste.

## 0.1.25

### Ajouts
- **Tout comme le jeu** : un nouveau bouton de l'Éditeur remet d'un coup tous les changements aux valeurs du jeu ; rien n'est perdu tant que vous n'enregistrez pas.
- **Partenaires des supertechniques** : une technique jouée à plusieurs indique maintenant ce qu'il faut à son partenaire : une autre technique, ou un élément.

## 0.1.24

### Ajouts
- **Formation sur un terrain** : dans l'onglet Équipes de l'Éditeur, la formation de l'équipe est dessinée sur un petit terrain, gardien, défenseurs, milieux et attaquants chacun de sa couleur, et suit la formation choisie.

## 0.1.23

### Ajouts
- **Tenues des équipes dans l'éditeur** : dans l'onglet Équipes de l'Éditeur, donnez à une équipe les tenues de n'importe quelle autre équipe : ses joueurs les portent alors, sur le terrain et dans les portraits.

## 0.1.22

### Ajouts
- **Équipement des équipes dans l'éditeur** : dans l'onglet Équipes de l'Éditeur, chaque équipe affiche maintenant les crampons et les gants de ses joueurs, que vous pouvez remplacer par n'importe quels crampons ou gants du jeu.

## 0.1.21

### Ajouts
- **Objets et boutiques dans l'éditeur** : deux nouveaux onglets dans l'Éditeur. Objets change le prix de chaque objet, et ce que rend une boisson ou un aliment. Boutiques change ce que vend chaque boutique : ajoutez, retirez ou échangez des objets, jusqu'à 32 par boutique.

## 0.1.20

### Ajouts
- **Matchs dans l'éditeur** : un nouvel onglet Matchs dans l'Éditeur change l'adversaire des matchs de l'histoire : choisissez n'importe quelle équipe, elle joue ce match à la place de celle du jeu. Le lieu et l'histoire autour du match restent les mêmes.

## 0.1.19

### Ajouts
- **Formations dans l'éditeur** : dans l'onglet Équipes de l'Éditeur, chaque équipe affiche maintenant sa formation (« 4-4-2 », « 3-5-2 »…), que vous pouvez changer. Les supertechniques jouées à deux ou à trois l'indiquent.

## 0.1.18

### Ajouts
- **Langue du texte du jeu** : Paramètres, Langue propose un nouveau choix « Texte du jeu » : le texte français de la cartouche, ou une des traductions installées en mod. Choisir une traduction l'active et désactive les autres ; elle apparaît au prochain lancement du jeu.

## 0.1.17

### Ajouts
- **Équipes dans l'éditeur** : l'onglet Éditeur modifie aussi les équipes : leur nom, leur capitaine et leurs joueurs avec leurs numéros de maillot (tapez le nom d'un joueur pour le choisir). Votre propre équipe est gardée dans votre sauvegarde : les changements valent pour les équipes que vous affrontez, et pour la vôtre dans une nouvelle partie.

## 0.1.16

### Ajouts
- **Éditeur** : un nouvel onglet Éditeur modifie les joueurs (noms, poste, élément, PV, PT, statistiques, supertechniques et le niveau où ils les apprennent) et les supertechniques (PT, puissance, élément), lus dans votre propre cartouche. Vos changements sont gardés comme le mod « Editor », que vous pouvez désactiver à tout moment ou partager : il ne contient que les changements, pas le jeu. Préparez d'abord le jeu ; les changements apparaissent au prochain lancement du jeu.

## 0.1.15

### Ajouté
- **Textures lissées** : un nouvel interrupteur dans Réglages, Affichage filtre les images de la 3D au lieu de montrer leurs pixels. Coupé par défaut, comme sur DS ; il faut le jeu 0.1.54 ou plus et une résolution 3D au-dessus de ×1.
- **Guide du joueur** : un guide des commandes, des sauvegardes, des réglages de l’image, de Discord, des mods et de quoi faire en cas de problème, en anglais et en français, accessible depuis la page GitHub du launcher.

## 0.1.14

### Modifié
- **Texte HD activé d’office** : les mods fournis avec le jeu (pour l’instant, le texte HD) s’installent et s’activent tout seuls. Tu peux les couper dans la page Mods, mais pas les désinstaller ; si tu en coupes un, il reste coupé.

## 0.1.13

### Ajouté
- **Bouton « Rejoindre » sur Discord** : tes amis voient un bouton « Rejoindre » sur ta présence Discord. Le multijoueur n’est pas encore là : pour l’instant, le bouton ouvre leur launcher et leur dit qu’il arrive bientôt.

## 0.1.12

### Ajouté
- **Discord dès le launcher** : dès que le launcher est ouvert, ton profil Discord affiche « Joue à Inazuma Eleven Recomp », « Dans le launcher ». Quand tu lances le jeu, il passe à ton chapitre et au niveau de ton équipe, puis revient quand tu quittes.

## 0.1.11

### Modifié
- **Discord affiche Inazuma Eleven Recomp** : pendant que tu joues, ton profil Discord affiche « Joue à Inazuma Eleven Recomp » avec le logo du launcher et le badge du jeu, ton chapitre et le niveau de ton équipe. C’est activé par défaut ; tu peux le couper dans Paramètres, À propos.

## 0.1.10

### Ajouté
- **Les illustrations de ta cartouche** : les images du launcher (accueil, sauvegardes, menu du jeu) sont maintenant celles du jeu, lues dans ta cartouche, sur ton PC. Rien n’est téléchargé. Si ton jeu est déjà préparé, elles apparaissent quelques secondes après l’ouverture du launcher.

## 0.1.9

### Ajouté
- **Recherche (Ctrl K)** : clique sur la barre de recherche ou appuie sur Ctrl K pour aller à une page, un réglage, une sauvegarde, un mod ou une langue, ou pour jouer, chercher les mises à jour, importer une sauvegarde, installer un mod ou ouvrir un dossier. Tape quelques lettres, choisis avec les flèches, Entrée pour y aller.

## 0.1.8

### Ajouté
- **De vrais réglages** : les pages Paramètres changent maintenant le jeu lui-même. Affichage : fenêtre ou plein écran, écrans en large ou l’un sur l’autre, résolution de la 3D, agrandissement de l’image, 3D plus fluide à 60 i/s, notifications des succès, et réglages avancés (API graphique, anticrénelage, agrandissement FSR 1). Son : le volume. Commandes : vitesse de l’avance rapide et retour en arrière. Le jeu les prend au prochain lancement.
- **Réinitialiser** : remet les réglages de la page comme le jeu les a de base.
- **À propos** : les versions du launcher et du jeu, et l’affichage sur le profil Discord.

### Changé
- **Une seule langue pour tout** : choisir la langue du launcher règle aussi celle du menu pause du jeu (anglais, français ou portugais).

### Retiré
- **Les réglages qui ne faisaient rien** : la luminosité et la synchronisation verticale, que le jeu n’a pas, sont enlevées.

## 0.1.7

### Changé
- **Les notes de version dans ta langue** : cette fenêtre montre les notes en français ou en anglais, selon ta langue.
- **Installateur en anglais** : l’installateur parle d’abord anglais, comme le launcher.

### Corrigé
- **Les notes de version sont de retour** : les versions 0.1.5 et 0.1.6 affichaient « Pas de détail pour cette version ». Chaque version arrive maintenant avec ses notes.
- **Plus d’ancien « IE Recomp » dans Windows** : la mise à jour enlève l’ancienne copie du launcher laissée par la version 0.1.1 et d’avant : son entrée dans le menu Démarrer, son ancienne icône et sa ligne dans la liste des applications. Ton jeu, tes sauvegardes et tes réglages restent.

## 0.1.6

### Changé
- **Les messages d’erreur dans ta langue** : quand quelque chose ne va pas (un fichier qui n’est pas un mod, une cartouche d’un autre jeu, un téléchargement qui échoue…), le message est maintenant dans la langue choisie, comme le reste du launcher.

## 0.1.5

### Ajouté
- **Vérification automatique des mises à jour** : le launcher cherche une nouvelle version toutes les 30 minutes, et quand tu reviens sur sa fenêtre. Le bouton de mise à jour s’allume tout seul.
- **Les notes de ta version** : cette fenêtre montre encore ce que ta version a apporté une fois que tout est à jour.

### Changé
- **L’anglais par défaut** : le launcher démarre en anglais ; choisis le français (ou une autre langue) dans le menu Langue, ton choix est gardé. Les noms des touches (Entrée, Échap…) suivent la langue.
- **Des fenêtres plus lisibles** : le titre d’une fenêtre (Nouveautés, confirmations) se distingue maintenant de son contenu.

### Corrigé
- **La préparation du jeu continue quand tu changes d’onglet** : aller sur un autre onglet puis revenir ne remet plus la barre à zéro, et ne dit plus qu’une préparation tourne déjà.
- **Déplacer la fenêtre depuis toute la barre du haut** : attrape le logo ou n’importe quel espace vide pour la déplacer ; double-clic pour l’agrandir.
- **Le logo n’est plus coupé** sur sa dernière lettre.

## 0.1.4

### Ajouté
- **Installer et désinstaller des mods** : clique sur « Installer un mod » (un .zip), ou glisse un dossier ou un .zip de mod sur la fenêtre. « Désinstaller » demande d’abord, et garde le mod de côté dans mods/.deleted, au cas où.

### Changé
- **Nouvelle icône** : le ballon et l’éclair, sur l’installateur, le menu Démarrer, le raccourci du bureau et la barre des tâches.

## 0.1.3

### Changé
- **Des dossiers mieux rangés** : les dossiers du launcher sur ton PC ont maintenant des noms anglais (game, backups, cartridge, downloads…). Tes dossiers existants sont renommés tout seuls au lancement, rien n’est perdu.

## 0.1.2

### Corrigé
- **La mise à jour ne tourne plus en boucle** : la version 0.1.1 se proposait sans fin. Mets à jour une fois et c’est fini.

### Changé
- **Trouve-le en tapant « Inazuma »** : le launcher s’appelle maintenant « Inazuma Eleven Recomp » dans Windows (menu Démarrer, recherche, applications installées). Après la mise à jour, tu peux désinstaller l’ancienne entrée « IE Recomp » ; tes sauvegardes restent.

## 0.1.1

### Ajouté
- **Un vrai installateur** : installe le launcher avec ie-recomp-setup.exe. Il apparaît dans le menu Démarrer et sur le bureau, et se désinstalle depuis les paramètres de Windows. Pas besoin des droits d’administrateur.
- **Mises à jour par l’installateur** : un clic sur « Mettre à jour », une petite barre de progression, et le launcher redémarre.

## 0.1.0

### Ajouté
- **Première version du launcher** : donne-lui ta cartouche d’Inazuma Eleven 2, il fabrique le jeu pour ton PC ; ensuite, joue, gère tes sauvegardes, tes mods et tes captures, et reçois les mises à jour en un clic.
