# Versionshinweise für Spieler

Übersetzung von en.md: gleiche Versionen, gleiche Einträge und gleiche Abschnittsüberschriften (übersetzt). Versionen vor 0.1.30 sind nur auf Englisch verfügbar. Neue Übersetzung: Korrekturen von deutschen Muttersprachlern sind willkommen.

## 0.1.33

### Hinzugefügt
- **Fünf neue Module**: Inazuma Eleven (Spanien), Inazuma Eleven 2 Tempesta di Fuoco und Bufera di Neve (Italien) sowie Inazuma Eleven 2 Tormenta de Fuego und Ventisca Eterna (Spanien) sind jetzt spielbar, jeweils mit ihrer HD-Text-Mod.
- **Inazuma Eleven (Japan) als Vorschau**: Das japanische Modul ist jetzt spielbar. Es bleibt als „Vorschau“ markiert, bis es weiter getestet ist; seine Spielstände werden angezeigt, lassen sich aber noch nicht bearbeiten.
- **Inazuma Eleven 3 (3DS) ist unterwegs**: Dein Modul wird erkannt und als Vorschau angezeigt; das Spiel erscheint bald in einer eigenen Version.
- **Spanisch und Deutsch**: Launcher und Pausenmenü gibt es jetzt auch auf Spanisch und Deutsch, insgesamt sechs Sprachen.
- **Unterer Bildschirm in einem zweiten Fenster**: Die Einstellung „Zweites Fenster“ öffnet den unteren Bildschirm in einem eigenen Fenster, etwa für einen zweiten Monitor. F4 tauscht die beiden Bildschirme.
- **30-fps-Begrenzung**: Das Spiel zeigt nur jedes zweite Bild, während Spiel, Ton und Steuerung mit voller Geschwindigkeit weiterlaufen. Praktisch mit Bildgenerierungs-Tools wie Lossless Scaling.
- **Breitbild 16:10**: Eine neue Auswahl neben 16:9 und 21:9. „Automatisch“ wählt sie auf Bildschirmen dieser Form, etwa beim Steam Deck.
- **Leistungsbenchmark**: Eine Schaltfläche auf der Seite „Anzeige“ im Pausenmenü misst etwa eine Minute lang die 3D-Auflösungen von ×1 bis ×4 und empfiehlt die höchste, die dein PC flüssig hält.
- **Steuerungsdiagramm**: Die Seite „Steuerung“ im Pausenmenü zeigt einen DS. Klicke auf eine seiner Tasten und drücke dann die Taste oder den Knopf, die du zuweisen willst.
- **Erfolge in RecompLauncher**: Das Spiel sendet seine Erfolge jetzt an RecompLauncher.
- **Discord für Inazuma Eleven**: Auf allen Modulen von Inazuma Eleven zeigt Discord, wo du bist, dein Spiel und den Live-Spielstand, wie bei Inazuma Eleven 2.
- **Spielstand-Editor für Inazuma Eleven**: Europäische Spielstände von Inazuma Eleven lassen sich jetzt ebenfalls bearbeiten: Punkte, Gegenstände, Level und Einstellungen.
- **Techniken im Spielstand-Editor**: Ändere die sechs gelernten Techniken jedes Spielers, in Inazuma Eleven und Inazuma Eleven 2.
- **Spiel-Editor für mehr Module**: Die englischen, italienischen und spanischen Module von Inazuma Eleven und Inazuma Eleven 2 haben jetzt den Spiel-Editor.
- **Bearbeitete und importierte Spielstände markiert**: Ein im Editor geänderter Spielstand zeigt „Bearbeitet“, ein importierter „Importiert“. Die Markierung bleibt dauerhaft, auch nach dem Wiederherstellen einer Sicherung.
- **Mac in RecompLauncher und Quiver**: Diese Kataloge können das Spiel jetzt auf einem Mac installieren.
- **Schärferes Bild auf dem Mac**: FXAA, SMAA und AMD FSR 1 funktionieren jetzt auch auf dem Mac.
- **Kleine Bildschirme**: Der Launcher passt sich Bildschirmen bis 1024 × 640 an, Handheld-PCs eingeschlossen.
- **Fehler melden**: Das Fenster sagt jetzt, dass Berichte im Kanal #bugs auf Discord öffentlich sind und dass dein Benutzername in den gesendeten Protokollen verborgen wird.

### Geändert
- **Einfachere Einstellungen**: acht Seiten statt dreizehn, nichts wird doppelt gefragt, und selten genutzte Bildeinstellungen sind eingeklappt. Sicherungen enthalten jetzt immer die Schnellspeicherungen, im von dir gewählten Speicherplatz. Text und Schaltflächen wachsen mit dem Fenster.
- **Modultitel**: Jedes Spiel zeigt groß den Originaltitel seines Moduls und darunter klein den Namen dieser Edition in deiner Sprache, wenn er abweicht. Die Kennzeichnung Region · Sprache ist immer korrekt, Strg K findet beide Namen, und ein Regionswechsel macht nie aus Firestorm Blizzard.
- **Breiteres Breitbild**: 3D-Figuren an den Bildrändern verschwinden nicht mehr zu früh, und die europäischen Module von Inazuma Eleven bekommen den breiten Touchscreen und die Tasche in den seitlichen Bereichen.
- **Schnelleres 3D bei hoher Auflösung**: Ab 3D ×2 wird das 3D-Bild auf bis zu vier Prozessorkernen gezeichnet; bei ×4 etwa 2,6-mal schneller.
- **Ein schlankerer Launcher**: Er liest nur die Teile eines Moduls, die er braucht, merkt sich, was er gefunden hat, und lange Aufgaben frieren sein Fenster nicht mehr ein.
- **Erster Start auf Englisch**: Der Launcher öffnet sich auf Englisch, bis du in den Einstellungen deine Sprache wählst.
- **Hintergründe aus deinem Modul**: Der Launcher hat keine eingebauten Hintergründe mehr; er nutzt ein Bild aus deinem Modul oder ein eigenes Bild.
- **Einfacher mit Tastatur und Controller**: Die Galerie zoomt und blättert mit den Pfeiltasten, Mods lassen sich per Tastatur umsortieren und zeigen ihre Konflikte klarer, und die Erfolgsseite zeigt deine Punkte.
- **Geprüfte Spielstand-Importe**: Ein leerer, beschädigter oder fremder Spielstand wird abgelehnt. Spielstände von DeSmuME (.dsv) und von Flashkarten werden angenommen.
- **Spielstände je Version**: Die Spielstände des gespielten Moduls stehen zuerst. Die mit einem anderen Modul erstellten (andere Region, oder Firestorm unter Blizzard) stehen unter „Andere Versionen“ und starten erst nach einer Warnung, mit der Schaltfläche „Trotzdem spielen“. Beim Import eines Spielstands eines anderen Spiels wird seine genaue Version genannt. Auch das Importieren fragt vorher, mit „Trotzdem importieren“. Beide Fragen haben das Kästchen „Diese Meldung nicht mehr anzeigen“; Einstellungen › Erweitert schaltet die Frage wieder ein.
- **Einstellungen für alle Spiele oder für ein Spiel**: Deine Vorlieben (Steuerung, Tastensymbole, Sprache, Lautstärke, Vollbild, VSync, Breitbild, Bildschirmfilter, Fenstergröße) sind jetzt in jedem Spiel gleich. Was von deinem PC oder vom Spiel abhängt (3D-Auflösung, Kantenglättung, FSR, Texturglättung, Zwischenbilder, Renderer, Bildratenlimit, Bildschirmanordnung) gilt pro Spiel, gleich in all seinen Versionen, damit ein anspruchsvolleres Spiel ein niedrigeres 3D behalten kann. Jede Einstellung sagt es: „Alle Spiele“ oder der Name des Spiels.

### Behoben
- **Spiel-Editor und Techniken**: Der Hinweis „ändert das Spiel für alle Spielstände“ steht jetzt oben auf der Seite, und die Techniken eines Spielers dort sind die, die er durch Stufenaufstiege lernt. Um die zu ändern, die er in deinem Spielstand schon kann, öffnet ein Knopf den Spielstand-Editor bei diesem Spieler.
- **Regionsetiketten** wie „Tormenta de Fuego · ES“ werden in der Spielstandliste und im Spielstandmenü nicht mehr abgeschnitten.
- **Modulwahl**: Ein schneller Wechsel zwischen Modulen, etwa Tempête de Feu → Tempête de Glace → Tempête de Feu, endete manchmal beim falschen. Das gewählte Modul wird jetzt immer angezeigt und gespielt.
- **Knackser im Ton**, wenn das Spiel nach einem fordernden Moment aufholte, und eine längere Tonverzögerung beim Start.
- **Eine feine Linie neben Dialogfenstern** im Breitbild.
- **Pausenmenü mit Controller**: B kehrt zur Seitenliste zurück, statt das Menü zu schließen; ein zweites Drücken setzt das Spiel fort.
- **Falsche Meldung „Datei fehlt“** auf der Seite „Troubleshoot“ von RecompLauncher.
- **Namen mit Akzenten in Spielständen**: Namen mit Buchstaben wie ñ, é oder ü aus europäischen Spielständen werden richtig angezeigt.
- **Emulator-Spielstände importieren**: Das Importfenster zeigt jetzt auch .dsv-Spielstände (DeSmuME); vorher ließen sich nur .sav-Dateien auswählen.
- **Ordner mit Akzenten** (Windows): Das Spiel läuft, auch wenn sein Ordnername akzentuierte oder japanische Zeichen enthält.
- **Bildschirme mit 120 bis 240 Hz**: Das Bild bleibt flüssig, ohne Tearing.
- **Exportierte Protokolle**: Dein Benutzername wird jetzt auch in den Pfaden exportierter Spielprotokolle verborgen.
- **Ein Spielprotokoll, das die Festplatte füllen konnte**, wenn im Spiel etwas schiefging.
- **Einstellungsdateien** werden sicher geschrieben: Wird das Spiel beim Speichern geschlossen, bleibt keine beschädigte Datei mehr zurück.
- **Fenster übereinander**: Esc und B schließen nur das oberste Fenster, und Tastenkürzel wirken nicht mehr auf die Seite dahinter.
- **Spiel-Editor**: Lange Listen zeigen alle Zeilen, nicht nur die ersten 300.
- **Viele Stabilitätskorrekturen** in Spiel und Launcher: Speicher, Ton, Hintergrundaufgaben und Bild.

## 0.1.32

### Hinzugefügt
- **Techniknamen in HD**: Mit einer in der HD-Text-Mod gewählten HD-Schriftart wird der über der 3D-Animation einer Spezialtechnik im Spiel angezeigte Name genauso scharf in der 3D-Auflösung gezeichnet wie der übrige Text.
- **Spieleinstellungen in RecompLauncher und Quiver**: Die Spielseite in diesen Katalogen zeigt nun die wichtigsten Einstellungen an.
- **macOS**: Ein Launcher für Mac (macOS 11 oder neuer), getestet auf Apple Silicon; Intel-Macs sollten ebenfalls funktionieren. Das Spielerhandbuch erklärt den ersten Start.
- **Linux getestet**: Die Linux-Dateien sind keine Beta mehr: getestet unter Fedora.
- **Linux-Anleitung**: Das Spielerhandbuch enthält nun einen Abschnitt für Linux: welche Datei herunterzuladen ist, wie man sie startet und welcher Compiler benötigt wird.
- **Automatische 3D-Auflösung**: Die neue Option „Auto“ erhöht oder senkt die 3D-Auflösung auf die Stufe, die dein PC flüssig halten kann. ×2 bleibt die Standardeinstellung.

### Geändert
- **Inazuma Eleven ist keine Vorschau mehr**: Die gesamte Geschichte wurde bis zum Abspann durchgespielt.
- **Europäische und italienische Versionen getestet**: Inazuma Eleven 2 Firestorm und Blizzard (Europa) sowie Inazuma Eleven (Europa, Italien) wurden geprüft: Spielstand laden, herumlaufen, Menüs und speichern.
- **Weniger CPU-Last**: Mit den Originalschriftzeichen des Spiels (Standard) fordert das Spiel den Prozessor etwas weniger.
- **Klarerer Name für die HD-Text-Mod**: „HD text (choose a font)“ („Texte HD (police au choix)“ bei französischen Modulen). Standardmäßig ändert sie nichts; wähle in ihren Optionen eine Schriftart, um den Text neu zeichnen zu lassen.
- **Jede Version erhält ihre integrierten Mods**: Das europäische Inazuma Eleven 2 erhält nun ebenfalls seine HD-Text-Mod.
- **Karten der Schnellspeicherungen** im Pausenmenü haben leicht abgerundete Ecken.

### Behoben
- **Verlangsamungen bei hoher 3D-Auflösung**: Wenn der PC nicht nachkommt (3D ×4 und höher), werden einzelne Bilder übersprungen, damit Spieltempo und Ton konstant bleiben.
- **Kleine Aussetzer im Ton**: Nach einer winzigen Lücke wurden bis zu 55 ms Stille eingefügt; jetzt wird nur die tatsächliche Lücke gefüllt.
- **Breitbild**: Der Touchpen funktioniert in den seitlichen Bereichen (französische und europäische Module); die rechts abgelegte Tasche erscheint wieder, wenn Breitbild ausgeschaltet wird; Klicks außerhalb des Bildes lösen nichts mehr aus.
- **Absturz beim Laden einer Schnellspeicherung bei 3D ×2 oder höher**.
- **Das Spiel konnte nach einem Absturz hängen bleiben**, statt sich mit seinem Bericht zu schließen.
- **Unlesbare Spieldaten**: Das Spiel meldet dies nun, statt sich kommentarlos zu beenden.
- **Mit dem Windows-Editor gespeicherte Einstellungsdatei**: Ein unsichtbares Zeichen am Dateianfang ließ das Spiel die erste Zeile überspringen.
- **Linux: graues Fenster** wenige Sekunden nach dem Start des Launchers (Fedora, Arch, SteamOS).
- **Deine gewählte HD-Schriftart bleibt erhalten**, auch nach dem neuen Namen der Mod.
- **Pausenmenü mit Controller**: Das Steuerkreuz bewegt sich nun durch die Einstellungen, links und rechts ändern sie, und Bestätigen sowie Zurück funktionieren.
- **3D-Bild, das zwischen scharf und pixelig flackerte**, bei 3D ×2 und höher unter hoher PC-Last.
- **Zwischenbilder** (flüssigeres 3D): pausieren automatisch, wenn der PC nicht mithält, statt das Spiel auszubremsen.
- **Feine dunkle Linien am Boden** entlang der Kanten des 3D-Bodens bei hoher Auflösung (Flussufer-Feld und andere Orte).
- **Breitbild: Gehen mit dem Touchpen** dreht nicht mehr um, wenn der Touchpen das 4:3-Bild verlässt.
- **Feine schräge Umrisse** wirkten im Pausenmenü und im Launcher auf manchen Bildschirmen gestrichelt (besonders unter Linux).
- **Linux: Tastaturfehler im Spielprotokoll**: Das Spiel startet nun mit deinen Systembibliotheken statt denen des Launchers.
- **Neustart aus dem Pausenmenü**: Die Launcher-Musik setzt beim Spielen nicht mehr wieder ein, und das Spielprotokoll läuft nach dem Neustart weiter.
- **Pausenmenü mit Controller**: Rechts aus der Seitenliste kehrt immer in die Seite zurück, und die gelbe Markierung wird ohne Lücke gezeichnet.
- **Linux: Der aktive Reiter** zeigt wieder seinen hellen Rahmen rundherum.
- **Hinweise unten im Launcher** („… ist bereit“) verschwinden nach einigen Sekunden wieder, statt über der Tastenleiste stehen zu bleiben.

## 0.1.31

### Hinzugefügt
- **Flüssiges Scrollen**: Die neue Einstellung VSync (Einstellungen › Anzeige, standardmäßig Auto) verhindert Ruckeln und Bildrisse beim Scrollen im Vollbild.
- **Breitbild in einer einzigen Einstellung**: Einstellungen › Anzeige bietet nun eine einzige Auswahl Breitbild — Auto, 16:9, 21:9 oder Aus —, die Fenster und 3D gemeinsam verbreitert wie im Pausenmenü; Auto richtet sich nach dem Format deines Bildschirms.
- **Touchscreen mit Controller**: Einstellungen › Steuerung regelt den Touchpen-Zeiger des Controllers: welcher Stick ihn bewegt, seine Geschwindigkeit, Beschleunigung sowie die Tasten zum Berühren.
- **Alle Regionen deines Moduls**: Das europäische Inazuma Eleven 2 Firestorm und Blizzard sowie das europäische und italienische Inazuma Eleven werden nun erkannt und jeweils als eigene Version neben den französischen gespeichert. Sie werden spielbar, sobald das Spiel-Kit ihre Region baut; das Spielemenü zeigt an, wenn eine noch wartet. Das japanische Inazuma Eleven wird erkannt, aber noch nicht unterstützt.
- **Regions-Abzeichen**: Ein kleines FR-, EU-, IT- oder JP-Abzeichen neben dem Spielnamen zeigt auf der Startseite sowie bei Spielständen, Galerie, Mods, Musik und Suche an, welches Modul du spielst.
- **Italienisch und Japanisch**: Der Launcher spricht nun auch Italienisch und Japanisch und startet in deiner Systemsprache, wenn diese Englisch, Französisch, Italienisch oder Japanisch ist.
- **Unterschiede zwischen Feuersturm und Eissturm**: Das (i) neben dem Spielnamen listet nun die jeweiligen Spieler, Spezialtechniken, Gegner und Trikots jeder Version auf und verbirgt Story-Unterschiede hinter „Spoiler anzeigen“.
- **Fehler direkt aus dem Launcher melden**: „Fehler melden“ (unten rechts oder unter Einstellungen › Erweitert) sendet Titel, Beschreibung, bis zu 3 Bildschirmfotos und das neueste Spielprotokoll an das Fehlerforum auf Discord, wobei Spiel, Versionen und System schon ausgefüllt sind. Klappt das Senden nicht, kannst du eine .zip-Datei speichern und selbst posten.
- **Diagnosemodus und Spielprotokolle** (Einstellungen › Erweitert): Jede Spielsitzung speichert ihr Protokoll (die letzten 10 pro Spiel) zum Lesen, Kopieren, Speichern oder Anhängen an einen Bericht; im Diagnosemodus schreibt das Spiel ausführliche Protokolle für die Fehlersuche.

### Geändert
- **Neue Standardeinstellungen**: Eine Neuinstallation startet auf Englisch, im Vollbild und mit Breitbild auf Auto, und Sicherungen nutzen bis zu 250 MB inklusive Schnellspeicherungen. Sicherungen auf dem alten Limit von 100 MB wechseln einmalig auf 250 MB; andere bereits gewählte Einstellungen bleiben erhalten.
- **Zurückspulen auf dem Controller**: L2 halten spult nun zurück, R2 halten spult weiterhin vor (Einstellungen › Steuerung).
- **Discord immer aktiv**: Dein Discord-Profil zeigt an, dass du spielst, solange die Discord-App geöffnet ist; der Schalter unter Einstellungen › Über wurde entfernt.
- **Ein Eintrag pro Spiel**: Das Spielemenü zeigt wieder einen Eintrag pro Spiel, Inazuma Eleven und Inazuma Eleven 2 (Feuersturm | Eissturm), mit Region und Sprache deines Moduls. „Modul hinzufügen“ listet kompatible Regionen auf, erkennt die Datei und ordnet sie selbstständig richtig ein; bei zwei Regionen desselben Spiels erscheint ein kleiner Umschalter FR / EU·EN.
- **3D-Auflösung nach Bildgröße**: Die Stufen nennen nun die tatsächliche Größe pro Bildschirm, von Original-DS (256 × 192) bis 2560 × 1920 mit kleinem Faktor, statt Bezeichnungen wie 720p, die bei Videos etwas anderes bedeuten.
- **Editoren nur für geprüfte Module**: Der Spielstand-Editor und der Editor bearbeiten französische Module; für andere Regionen zeigen sie Daten schreibgeschützt an, bis deren Aufbau geprüft ist.

### Behoben
- **Modul aus dem Spielemenü hinzufügen**: Nach der Dateiauswahl erscheint die Vorbereitung nun wie beim ersten Modul sichtbar auf der Startseite mit Fortschritt, statt unsichtbar hinter einem Fehler zu laufen; Abbrechen funktioniert in jedem Schritt und hinterlässt keine halben Kopien; der Launcher bittet nicht mehr darum, ein bereits geschlossenes Spiel zu schließen; und das Spielemenü hat nur noch ein einziges „Modul hinzufügen“.
- **Größeres Fenster und klarerer Einstieg**: Der Launcher öffnet größer (etwa drei Viertel des Bildschirms), die untere Tastenleiste lässt keinen Text mehr durchscheinen, die Willkommensseite passt ohne Scrollen (die Liste akzeptierter Module öffnet auf Wunsch), und vor dem ersten Modul zeigt das Spielemenü „Noch kein Spiel“ statt einen Titel zu nennen.
- **Schnellspeicherungen mit Mods**: Die Liste der Schnellspeicherungen nennt nun die zu jeder Gruppe gehörigen Mods, und dieselben Mods finden ihre Schnellspeicherungen auch wieder, nachdem der Editor seine Mod neu gespeichert hat oder eine Mod unter einem anderen Namen zurückgelegt wurde.

## 0.1.30

### Hinzugefügt
- **Inazuma Eleven 1**: Dein französisches Modul von Inazuma Eleven wird nun wie IE2 erkannt und vorbereitet. Wähle es oben im Spielemenü; es besitzt eigene Spielstände, Einstellungen, Mods, Bildschirmfotos und einen eigenen Editor. Benötigt Spiel-Kit 0.1.60, das der Launcher selbst herunterlädt.
- **Navigation mit Tastatur und Controller**: Pfeiltasten oder Steuerkreuz wechseln zwischen Schaltflächen, Eingabe (A) bestätigt, Esc (B) schließt und Q / E (LB / RB) wechseln den Reiter, wie unten am Bildschirm angezeigt.
- **Galerie: Großansicht und Löschen**: Ein Doppelklick (oder Eingabe, A) vergrößert ein Bildschirmfoto, und Entf (Y) legt es nach Bestätigung beiseite.
- **Editor: mehr Details zu Spielen**: Gegnerlevel, Spielfeld, Regel, Musik, Starthalbzeit, VS-Bildschirm und ob der Gegner bereits rekrutierte Spieler behält.
- **Editor: Rekrutierungspreise**: Die Spielerseite zeigt und ändert das Beitrittslevel sowie die Kosten in Freundschaftspunkten.

### Geändert
- **Jede Spieleinstellung an einem Ort**: Anzeige, Ton, Vorspulen, Zurückspulen und Erfolgsbenachrichtigungen werden nun allein im Pausenmenü des Spiels eingestellt und sofort angewendet. Der Launcher behält Sprache, Tastensymbole, Sicherungen, Updates, Ordner und Discord.
- **Spielstände und Mods nach Spiel getrennt**: Spielstände und Mods von IE1 erscheinen nur unter IE1, die von IE2 nur unter IE2.

### Behoben
- **Spielstände anderer Regionen**: Ein Spielstand von einem spanischen, europäischen oder anderen Modul erscheint nun unter beiden IE2-Versionen mit einer kleinen Kennzeichnung seines Moduls.
- **Xbox-Controller über Bluetooth**: Zeigt nun Xbox- statt PlayStation-Tasten an.
- **Wirkungslose Schaltflächen**: Wurden entfernt, und die Spielstand-Schaltfläche über den Erfolgen öffnet die Spielstandsliste.
