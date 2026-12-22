# Häufige Fragen (FAQ)

<sub><a href="faq.md">English</a> · <a href="faq.fr.md">Français</a> · <a href="faq.it.md">Italiano</a> · <a href="faq.ja.md">日本語</a> · <a href="faq.es.md">Español</a> · <b>Deutsch</b></sub>

> Neue Übersetzung: Korrekturen von deutschen Muttersprachlern sind willkommen.

### Ist das ein Emulator?
Nein. Der Spielcode wird einmalig in Code für deinen PC übersetzt (statische Neukompilierung) und dann auf deinem Computer gebaut. Nur die Bestandteile des DS, mit denen das Spiel kommuniziert (Bildschirme, Ton, Touchscreen, Spielstände), werden in der Engine nachgebaut.

### Ist es kostenlos? Brauche ich ein Konto?
Kostenlos und ohne Konto. Es werden keinerlei Daten verschickt, abgesehen von dem, was Discord auf deinem Profil anzeigt, solange die Discord-App geöffnet ist.

### Woher bekomme ich das Spiel?
Von deinem eigenen Modul: IE Recomp liefert keinerlei Spieldaten mit und lädt niemals ein Spiel herunter. Du brauchst die `.nds`-Datei (oder für *Inazuma Eleven 3* in der nächsten Version einen entschlüsselten `.3ds`- / `.cci`-Dump) eines unterstützten Spielmoduls (siehe nächste Frage), erstellt aus einem Modul, das du besitzt.

### Welche Versionen funktionieren?
Von Anfang bis Ende spielbar: das französische *Inazuma Eleven 2* (*Tempête de Feu* `BEEF`, *Tempête de Glace* `BEBF`) und das französische *Inazuma Eleven* (`YEEF`), Geschichte und Post-Game. Spielbar und getestet (dasselbe Programm, mit einem Spielstand geprüft: Laden, Herumlaufen, Menüs, Speichern): das europäische englische *Inazuma Eleven 2: Firestorm* und *Blizzard* (`BEEP`, `BEBP`) sowie das europäische englische und italienische *Inazuma Eleven* (`YEEP`, `YEEI`). In der nächsten Version (insgesamt 19 Module): spanisches *Inazuma Eleven* (`YEES`), japanisches *Inazuma Eleven* (`YEEJ`, 2008 — **Vorschau**), italienisches *Inazuma Eleven 2* (*Tempesta di Fuoco* `BEEI`, *Bufera di Neve* `BEBI`), spanisches *Inazuma Eleven 2* (*Tormenta de Fuego* `BEES`, *Ventisca Eterna* `BEBS`) und alle 6 europäischen Nintendo-3DS-Editionen von *Inazuma Eleven 3* (*Team Oger greift an!* `AXGP`/`AXGZ`, *Explosion* `AXBP`/`AXBZ`, *Kettenblitz* `AXSP`/`AXSZ` — **Vorschau**). Spielstand-Editor (Punkte, Items, Spielerlevel und die 6 erlernten Spezialtechniken jedes Spielers) und Spieleditor unterstützen alle 4 europäischen *Inazuma-Eleven*- und alle 8 europäischen *Inazuma-Eleven-2*-Module (in der nächsten Version für IE1 und EN/IT/ES-IE2), während die japanische Version `YEEJ` schreibgeschützt bleibt. Der Launcher prüft die Datei und zeigt dir Spiel und Region an. Den Fortschritt jeder Version findest du unter [Status](lang/README.de.md#status).

### In welchen Sprachen gibt es den Launcher?
Englisch, Französisch, Italienisch, Japanisch, Spanisch und Deutsch im gesamten Launcher, im Pausenmenü des Spiels, in den Handbüchern und auf der Website: Beim ersten Start öffnet er auf Englisch, und unter Einstellungen › Launcher kannst du die Sprache ändern. Korrekturen von Muttersprachlern sind jederzeit willkommen.

### Kann ich meinen Spielstand vom DS oder einem Emulator behalten?
Ja: Importiere deine `.sav`-Datei (oder DeSmuME-`.dsv`) im Reiter Spielstände (oder auf der Startseite). Der Launcher prüft, ob die Datei zum gewählten Spiel passt (und normalisiert 512-KiB- / `.dsv`-Dateien auf 64 KiB), und legt vor jeder Sitzung eine Sicherung deiner Spielstände an.

### Meine Schnellspeicherungen funktionieren nach einem Update nicht mehr.
Schnellspeicherungen funktionieren nur mit genau der Spielversion, die sie erstellt hat. Dein regulärer Spielstand im Spiel ist niemals betroffen: Lade ihn und speichere im Spiel erneut. Nutze Schnellspeicherungen als Komfortfunktion, nicht als einzigen Spielstand.

### Windows meldet „Der Computer wurde durch Windows geschützt“.
Das Installationsprogramm ist noch nicht signiert. Klicke auf „Weitere Informationen“ und dann auf „Trotzdem ausführen“.

### Das Spiel läuft langsam.
Senke zuerst die 3D-Auflösung (oder stelle sie im Pausenmenü des Spiels › Anzeige auf Auto): ×2 ist der Standard; ×4 und höher benötigen einen Mehrkernprozessor (das nächste Spiel-Kit bringt Mehrkern-3D-Rendering und eine 30-fps-Bildratenbegrenzung).

### Funktioniert es unter Linux oder macOS?
Ja, beide sind getestet. Linux: AppImage oder tar.xz auf der Releases-Seite mit dem C++-Compiler des Systems (getestet unter Fedora): siehe [Unter Linux](player-guide.de.md#unter-linux). macOS: die `.dmg`-Datei auf der Releases-Seite (macOS 11 oder neuer), getestet auf Apple Silicon (mit nativen Metal-GPU-Shadern für FXAA, SMAA und AMD FSR 1 in der nächsten Version); Intel-Macs sollten ebenfalls laufen: siehe [Auf dem Mac](player-guide.de.md#auf-dem-mac). Android: derzeit noch keine öffentliche Version.

### Wird es eine iOS-Version (iPhone / iPad) geben?
Nicht im App Store: Apples Regeln verhindern statische Neukompilierung, ohne Spielcode mitzuliefern (was IE Recomp niemals tut). Eine iOS-Version kommt nur per Sideloading infrage, erst nach Android und *Inazuma Eleven 3* (3DS).

### Wie melde ich einen Fehler?
[Öffne ein Issue auf GitHub](https://github.com/NassCT/ie-recomp/issues/new) oder frage auf [Discord](https://discord.gg/wWQhqh8KJU). Unter [Beitragen](../CONTRIBUTING.md#report-a-bug) (Englisch) steht, welche Angaben hilfreich sind.
