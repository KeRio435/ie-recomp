# Questions fréquentes

<sub><a href="faq.md">English</a> · <b>Français</b> · <a href="faq.it.md">Italiano</a> · <a href="faq.ja.md">日本語</a> · <a href="faq.es.md">Español</a> · <a href="faq.de.md">Deutsch</a></sub>

### C'est un émulateur ?
Non. Le code du jeu est traduit une fois en code pour ton PC (recompilation statique), puis construit sur ton ordinateur. Seules les parties de la DS auxquelles le jeu parle (écrans, son, écran tactile, sauvegardes) sont reconstruites dans le moteur.

### C'est gratuit ? Il faut un compte ?
Gratuit, sans compte. Rien n'est envoyé nulle part, à part ce que Discord affiche sur ton profil quand son application est ouverte.

### Où trouver le jeu ?
Dans ta propre cartouche : IE Recomp ne fournit aucune donnée du jeu et ne télécharge jamais le jeu. Il te faut le fichier `.nds` (ou, dans la prochaine version, une copie `.3ds` / `.cci` déchiffrée pour *Inazuma Eleven 3* européen) fait depuis une cartouche que tu possèdes (voir la question suivante).

### Quelles versions marchent ?
Jouables du début à la fin : *Inazuma Eleven 2* en français (*Tempête de Feu* `BEEF`, *Tempête de Glace* `BEBF`) et *Inazuma Eleven* en français (`YEEF`), histoire et après-jeu. Jouables et testées (le même programme, vérifié avec une sauvegarde : chargement, balade, menus, sauvegarde) : *Inazuma Eleven 2 : Firestorm* et *Blizzard* européennes en anglais (`BEEP`, `BEBP`) et *Inazuma Eleven* européenne anglaise et italienne (`YEEP`, `YEEI`). Dans la prochaine version (19 cartouches au total) : *Inazuma Eleven* espagnol (`YEES`), *Inazuma Eleven* japonais (`YEEJ`, 2008 — **Aperçu**), *Inazuma Eleven 2* italien (*Tempesta di Fuoco* `BEEI`, *Bufera di Neve* `BEBI`), *Inazuma Eleven 2* espagnol (*Tormenta de Fuego* `BEES`, *Ventisca Eterna* `BEBS`) et les 6 éditions européennes Nintendo 3DS d'*Inazuma Eleven 3* (*Les Ogres attaquent !* `AXGP`/`AXGZ`, *Feu Explosif* `AXBP`/`AXBZ`, *Foudre Céleste* `AXSP`/`AXSZ` — **Aperçu**). L'éditeur de sauvegarde (points, objets, niveau des joueurs et les 6 techniques spéciales apprises de chaque joueur) et l'éditeur du jeu prennent en charge les 4 cartouches européennes d'*Inazuma Eleven* et les 8 d'*Inazuma Eleven 2* (dans la prochaine version pour IE1 et IE2 EN/IT/ES), tandis que la version japonaise `YEEJ` reste en lecture seule. Le launcher vérifie le fichier et te dit de quel jeu et de quelle région il s'agit. L'avancement de chaque version : [Où en est le projet](lang/README.fr.md#où-en-est-le-projet).

### En quelles langues est le launcher ?
Anglais, français, italien, japonais, espagnol et allemand dans tout le launcher, le menu pause du jeu, les guides et le site web : au premier lancement, il s'ouvre en anglais, et Paramètres › Launcher change la langue. Les corrections de locuteurs natifs sont toujours les bienvenues.

### Je peux garder ma sauvegarde de la DS ou d'un émulateur ?
Oui : importe ton `.sav` (ou `.dsv` de DeSmuME) dans l'onglet Sauvegardes (ou depuis l'accueil). Le launcher vérifie que le fichier correspond au jeu choisi (et normalise les sauvegardes 512 Kio / `.dsv` en 64 Kio) et garde une copie de sécurité de tes sauvegardes avant chaque partie.

### Mes sauvegardes rapides ne marchent plus après une mise à jour.
Une sauvegarde rapide ne marche qu'avec la version du jeu qui l'a créée. Ta sauvegarde du jeu, elle, n'est jamais touchée : charge-la et sauvegarde à nouveau dans le jeu. Les sauvegardes rapides sont un confort, pas ta seule sauvegarde.

### Windows affiche « Windows a protégé votre ordinateur ».
L'installateur n'est pas encore signé. Clique sur « Informations complémentaires », puis « Exécuter quand même ».

### Le jeu rame.
Baisse d'abord la résolution 3D (ou passe-la sur Auto dans le menu pause du jeu › Affichage) : ×2 par défaut ; ×4 et plus demandent un processeur à plusieurs cœurs (le prochain kit du jeu ajoute le rendu 3D multi-cœur et une limite 30 i/s).

### Ça marche sur Linux ou macOS ?
Oui, les deux sont testés. Linux : AppImage ou tar.xz sur la page des versions, avec le compilateur C++ du système (testé sur Fedora) : voir [Sur Linux](player-guide.fr.md#sur-linux). macOS : le .dmg sur la page des versions (macOS 11 ou plus récent), testé sur Apple silicon (avec shaders GPU Metal natifs pour FXAA, SMAA et AMD FSR 1 dans la prochaine version) ; les Mac Intel devraient marcher aussi : voir [Sur Mac](player-guide.fr.md#sur-mac). Android : pas de version publique pour l'instant.

### Une version iOS (iPhone / iPad) est-elle prévue ?
Pas sur l'App Store : les règles d'Apple empêchent la recompilation statique sans distribuer le code du jeu (ce qu'IE Recomp ne fera jamais). Une version iOS ne sera envisagée qu'en sideloading (installation hors App Store), après Android et *Inazuma Eleven 3* (3DS).

### Comment signaler un bug ?
[Ouvre un ticket](https://github.com/NassCT/ie-recomp/issues/new) ou demande sur [Discord](https://discord.gg/wWQhqh8KJU). Voir [Contribuer](../CONTRIBUTING.md#report-a-bug) pour ce qu'il faut indiquer.
