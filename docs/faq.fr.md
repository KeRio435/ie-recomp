# Questions fréquentes

<sub><a href="faq.md">English</a> · <b>Français</b> · <a href="faq.it.md">Italiano</a> · <a href="faq.ja.md">日本語</a> · <a href="faq.es.md">Español</a> · <a href="faq.de.md">Deutsch</a></sub>

### C'est un émulateur ?
Non. Le code du jeu est traduit une fois en code pour ton PC (recompilation statique), puis construit sur ton ordinateur. Seules les parties de la DS auxquelles le jeu parle (écrans, son, écran tactile, sauvegardes) sont reconstruites dans le moteur.

### C'est gratuit ? Il faut un compte ?
Gratuit, sans compte. Rien n'est envoyé nulle part, à part ce que Discord affiche sur ton profil quand son application est ouverte.

### Où trouver le jeu ?
Dans ta propre cartouche : IE Recomp ne fournit aucune donnée du jeu et ne télécharge jamais le jeu. Il te faut le fichier `.nds` d'une cartouche prise en charge (voir la question suivante), fait depuis une cartouche que tu possèdes.

### Quelles versions marchent ?
Jouables du début à la fin : *Inazuma Eleven 2* en français (*Tempête de Feu* `BEEF`, *Tempête de Glace* `BEBF`) et *Inazuma Eleven* en français (`YEEF`), histoire et après-jeu. Jouables et testées (le même programme, vérifié avec une sauvegarde : chargement, balade, menus, sauvegarde) : *Inazuma Eleven 2 : Firestorm* et *Blizzard* européennes (`BEEP`, `BEBP`) et *Inazuma Eleven* européenne et italienne (`YEEP`, `YEEI`). L'*Inazuma Eleven* japonais (`YEEJ`) est reconnu mais pas encore pris en charge. Le launcher vérifie le fichier et te dit de quel jeu et de quelle région il s'agit. L'avancement de chaque version : [Où en est le projet](lang/README.fr.md#où-en-est-le-projet). *Inazuma Eleven 3* (3DS) est commencé ; les autres jeux viendront plus tard.

### En quelles langues est le launcher ?
Anglais, français, italien, japonais, espagnol et allemand : au premier lancement, il s'ouvre en anglais, et Paramètres › Langue change la langue. Les traductions italienne, japonaise, espagnole et allemande accueillent volontiers les corrections de locuteurs natifs.

### Je peux garder ma sauvegarde de la DS ou d'un émulateur ?
Oui : importe ton `.sav` dans l'onglet Sauvegardes (ou depuis l'accueil). Le launcher garde une copie de tes sauvegardes avant chaque partie.

### Mes états sauvegardés ne marchent plus après une mise à jour.
Un état sauvegardé ne marche qu'avec la version du jeu qui l'a créé. Ta sauvegarde du jeu, elle, n'est jamais touchée : charge-la et sauvegarde à nouveau dans le jeu. Les états sauvegardés sont un confort, pas ta seule sauvegarde.

### Windows affiche « Windows a protégé votre ordinateur ».
L'installateur n'est pas encore signé. Clique sur « Informations complémentaires », puis « Exécuter quand même ».

### Le jeu rame.
Baisse d'abord la résolution 3D (menu pause du jeu, Affichage) : ×2 par défaut ; ×4 et plus demandent un processeur à plusieurs cœurs.

### Ça marche sur Linux ou macOS ?
Oui, les deux sont testés. Linux : AppImage ou tar.xz sur la page des versions, avec le compilateur C++ du système (testé sur Fedora) : voir [Sur Linux](player-guide.fr.md#sur-linux). macOS : le .dmg sur la page des versions (macOS 11 ou plus récent), testé sur Apple silicon ; les Mac Intel devraient marcher aussi : voir [Sur Mac](player-guide.fr.md#sur-mac). Android : pas de version publique pour l'instant.

### Une version iOS (iPhone / iPad) est-elle prévue ?
Pas sur l'App Store : les règles d'Apple empêchent la recompilation statique sans distribuer le code du jeu (ce qu'IE Recomp ne fera jamais). Une version iOS ne sera envisagée qu'en sideloading (installation hors App Store), après Android et *Inazuma Eleven 3* (3DS).

### Comment signaler un bug ?
[Ouvre un ticket](https://github.com/NassCT/ie-recomp/issues/new) ou demande sur [Discord](https://discord.gg/wWQhqh8KJU). Voir [Contribuer](../CONTRIBUTING.md#report-a-bug) pour ce qu'il faut indiquer.
