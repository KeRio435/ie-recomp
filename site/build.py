#!/usr/bin/env python3
"""Builds the IE Recomp website (static pages in EN, FR, ES, IT, DE, JA for search engines and new players).

    python3 site/build.py --out _site --url https://example.org/ [--version 0.1.32]

Environment (all optional, set as repository variables in the Pages workflow):
  GOOGLE_SITE_VERIFICATION  content of Google Search Console's <meta name="google-site-verification">
  BING_SITE_VERIFICATION    content of Bing Webmaster Tools' <meta name="msvalidate.01">
  INDEXNOW_KEY              IndexNow key (8 to 128 letters, digits or dashes): written as <key>.txt

The pages are written from one table of texts per language (TEXTS), so all six languages stay
the same page; robots.txt and llms.txt get the site address and the version; sitemap.xml lists
every page with its alternate-language cross-links (hreflang) and today's date.
"""

import argparse
import datetime
import html
import json
import os
import re
import shutil
from pathlib import Path

HERE = Path(__file__).resolve().parent
MEDIA = HERE.parent / "docs" / "media"
REPO = "https://github.com/NassCT/ie-recomp"
DOWNLOAD = REPO + "/releases/latest"
ENGINE = "https://github.com/NassCT/ie-recomp-engine"
DISCORD = "https://discord.gg/wWQhqh8KJU"
DECOMPBUDDY = "https://decompbuddy.com/games/inazuma-eleven-ie-recomp-nintendo-ds"
RECOMPLAUNCHER = "https://recomplauncher.com/game/ie-recomp"
# Pictures already shown in the README (before/after comparisons and the launcher).
PICTURES = ["logo.png", "compare-field-recomp.webp", "compare-match-recomp.webp", "launcher-home.webp"]

TEXTS = {
    "en": {
        "path": "",
        "locale": "en_US",
        "label": "English",
        "short": "EN",
        "lang_label": "Languages",
        "title": "Inazuma Eleven Recomp: Inazuma Eleven 2 on PC (IE Recomp)",
        "description": "Play Inazuma Eleven 2 Firestorm and Blizzard natively on PC (Windows, Linux, macOS): HD 3D, widescreen, 60 fps, mods. Free and open source, from your own DS cartridge.",
        "nav": ["Download", "How it works", "FAQ", "Discord"],
        "h1": "Inazuma Eleven 2 and Inazuma Eleven, native on PC",
        "lead": "IE Recomp rebuilds the Nintendo DS games for Windows, Linux and macOS from your own cartridge: sharper 3D up to 4K, widescreen, 60 fps, a controller, mods and savestates. Free, open source and unofficial.",
        "download": "Download the launcher",
        "source": "Source code on GitHub",
        "caption": "Inazuma Eleven 2 in IE Recomp: 3D ×4, widescreen 16:9, HD text.",
        "features_h": "What you get",
        "features": [
            ("HD and widescreen", "3D drawn up to ×10 (near 4K), 16:9 and 21:9 widescreen, smoothing (SMAA, FXAA, FSR 1), sharp HD text."),
            ("Smooth play", "60 fps 3D, fast-forward, rewind, savestates, keyboard and controller with rumble."),
            ("Mods and editor", "HD texture packs, translations, and an editor for players, special moves, shops and matches."),
            ("A real launcher", "Saves with automatic backups, achievements, gallery, music player, updates, Discord Rich Presence."),
        ],
        "games_h": "Supported games",
        "games": "<b>Inazuma Eleven 2: Firestorm and Blizzard</b> (French « Tempête de Feu / Tempête de Glace » and European English cartridges) and <b>Inazuma Eleven</b> (French, English and Italian cartridges): the French versions are played to the end credits, then the post-game; the European and Italian ones run the same program and are tested. Interface in English, French, Italian and Japanese.",
        "how_h": "How it works",
        "how": [
            "Download the launcher for Windows 10/11, Linux or macOS.",
            "Give it the .nds file dumped from your own Inazuma Eleven cartridge.",
            "The launcher builds the game for your PC (a few minutes, once), then you play.",
        ],
        "legal": "IE Recomp contains no game data and never downloads any: you need your own cartridge. It is a fan project, not affiliated with LEVEL-5 or Nintendo.",
        "faq_h": "Questions",
        "faq": [
            ("Can I play Inazuma Eleven 2 on PC?", "Yes: IE Recomp runs Inazuma Eleven 2 Firestorm and Blizzard natively on Windows, Linux and macOS, from your own DS cartridge."),
            ("Is it an emulator?", "No. It is a static recompilation: the DS code is translated to native C++ and built for your PC, which is how it reaches HD, widescreen and 60 fps."),
            ("Does it include the game or a ROM?", "No. IE Recomp contains no game files. You dump your own cartridge and the launcher builds the game from it."),
            ("Is it Inazuma Eleven Re?", "No. Inazuma Eleven Re is LEVEL-5's official remake. IE Recomp is an unofficial fan port of the original DS games."),
            ("Is it free?", "Yes, free and open source (MIT), with no ads and no account."),
            ("Does it run on Linux or Mac?", "Yes, both are tested. Linux: AppImage or tar.xz, with the system's C++ compiler (tested on Fedora). macOS: a .dmg for macOS 11 or later, tested on Apple silicon; Intel Macs should work too. The player guide has a part for each."),
            ("Will there be an iOS version?", "Not on the App Store: Apple's rules prevent static recompilation without distributing game code. An iOS version will only be considered via sideloading, after Android and Inazuma Eleven 3 (3DS)."),
        ],
        "footer": "IE Recomp, an unofficial fan project by NassCT and contributors. Inazuma Eleven is a trademark of LEVEL-5. Not affiliated with LEVEL-5 or Nintendo.",
    },
    "fr": {
        "path": "fr/",
        "locale": "fr_FR",
        "label": "Français",
        "short": "FR",
        "lang_label": "Langues",
        "title": "Inazuma Eleven Recomp : Inazuma Eleven 2 sur PC (IE Recomp)",
        "description": "Joue à Inazuma Eleven 2 Tempête de Feu et de Glace en natif sur PC (Windows, Linux, macOS) : 3D HD, écran large, 60 fps, mods. Gratuit, depuis ta cartouche DS.",
        "nav": ["Télécharger", "Comment ça marche", "Questions", "Discord"],
        "h1": "Inazuma Eleven 2 et Inazuma Eleven, en natif sur PC",
        "lead": "IE Recomp reconstruit les jeux Nintendo DS pour Windows, Linux et macOS depuis ta propre cartouche : 3D nette jusqu'en 4K, écran large, 60 fps, manette, mods et sauvegardes rapides. Gratuit, open source et non officiel.",
        "download": "Télécharger le launcher",
        "source": "Code source sur GitHub",
        "caption": "Inazuma Eleven 2 dans IE Recomp : 3D ×4, écran large 16:9, texte HD.",
        "features_h": "Ce que tu y gagnes",
        "features": [
            ("HD et écran large", "3D dessinée jusqu'à ×10 (presque 4K), écran large 16:9 et 21:9, lissage (SMAA, FXAA, FSR 1), texte HD net."),
            ("Confort de jeu", "3D à 60 fps, accélération, retour en arrière, sauvegardes rapides, clavier et manette avec vibrations."),
            ("Mods et éditeur", "Packs de textures HD, traductions, et un éditeur de joueurs, techniques, boutiques et matchs."),
            ("Un vrai launcher", "Sauvegardes avec copies de sécurité, succès, galerie, lecteur de musique, mises à jour, présence Discord."),
        ],
        "games_h": "Jeux pris en charge",
        "games": "<b>Inazuma Eleven 2 : Tempête de Feu et Tempête de Glace</b> (cartouches françaises et européennes anglaises « Firestorm / Blizzard ») et <b>Inazuma Eleven</b> (cartouches française, anglaise et italienne) : les versions françaises sont jouées jusqu'au générique, puis l'après-jeu ; les européennes et l'italienne font tourner le même programme et sont testées. Interface en français, anglais, italien et japonais.",
        "how_h": "Comment ça marche",
        "how": [
            "Télécharge le launcher pour Windows 10/11, Linux ou macOS.",
            "Donne-lui le fichier .nds copié depuis ta propre cartouche Inazuma Eleven.",
            "Le launcher prépare le jeu pour ton PC (quelques minutes, une seule fois), puis tu joues.",
        ],
        "legal": "IE Recomp ne contient aucune donnée du jeu et n'en télécharge jamais : il te faut ta propre cartouche. C'est un projet de fans, sans lien avec LEVEL-5 ni Nintendo.",
        "faq_h": "Questions",
        "faq": [
            ("Peut-on jouer à Inazuma Eleven 2 sur PC ?", "Oui : IE Recomp fait tourner Inazuma Eleven 2 Tempête de Feu et Tempête de Glace en natif sous Windows, Linux et macOS, depuis ta propre cartouche DS."),
            ("C'est un émulateur ?", "Non. C'est une recompilation statique : le code de la DS est traduit en C++ natif et compilé pour ton PC, ce qui permet la HD, l'écran large et le 60 fps."),
            ("Le jeu ou une ROM est-il fourni ?", "Non. IE Recomp ne contient aucun fichier du jeu. Tu copies ta propre cartouche et le launcher prépare le jeu à partir d'elle."),
            ("C'est Inazuma Eleven Re ?", "Non. Inazuma Eleven Re est le remake officiel de LEVEL-5. IE Recomp est un portage non officiel, par des fans, des jeux DS d'origine."),
            ("C'est gratuit ?", "Oui, gratuit et open source (MIT), sans publicité ni compte."),
            ("Ça marche sous Linux ou sur Mac ?", "Oui, les deux sont testés. Linux : AppImage ou tar.xz, avec le compilateur C++ du système (testé sur Fedora). macOS : un .dmg pour macOS 11 ou plus récent, testé sur Apple silicon ; les Mac Intel devraient marcher aussi. Le guide du joueur a une partie pour chacun."),
            ("Une version iOS est-elle prévue ?", "Pas sur l'App Store : les règles d'Apple empêchent la recompilation statique sans distribuer le code du jeu. Une version iOS ne sera envisagée qu'en sideloading, après Android et Inazuma Eleven 3 (3DS)."),
        ],
        "footer": "IE Recomp, projet de fans non officiel de NassCT et ses contributeurs. Inazuma Eleven est une marque de LEVEL-5. Sans lien avec LEVEL-5 ni Nintendo.",
    },
    "es": {
        "path": "es/",
        "locale": "es_ES",
        "label": "Español",
        "short": "ES",
        "lang_label": "Idiomas",
        "title": "Inazuma Eleven Recomp: Inazuma Eleven 2 en PC (IE Recomp)",
        "description": "Juega a Inazuma Eleven 2 Tormenta de Fuego y Ventisca Eterna en PC (Windows, Linux, macOS): 3D HD, pantalla panorámica, 60 fps y mods. Gratis, con tu cartucho.",
        "nav": ["Descargar", "Cómo funciona", "Preguntas", "Discord"],
        "h1": "Inazuma Eleven 2 e Inazuma Eleven, nativos en PC",
        "lead": "IE Recomp reconstruye los juegos de Nintendo DS para Windows, Linux y macOS a partir de tu propio cartucho: 3D más nítido hasta 4K, pantalla panorámica, 60 fps, mando, mods y guardados rápidos. Gratis, de código abierto y no oficial.",
        "download": "Descargar el lanzador",
        "source": "Código fuente en GitHub",
        "caption": "Inazuma Eleven 2 en IE Recomp: 3D ×4, pantalla panorámica 16:9, texto HD.",
        "features_h": "Qué incluye",
        "features": [
            ("HD y pantalla panorámica", "3D renderizado hasta ×10 (casi 4K), pantalla panorámica 16:9 y 21:9, suavizado (SMAA, FXAA, FSR 1) y texto HD nítido."),
            ("Comodidad de juego", "3D a 60 fps, avance rápido, rebobinado, guardados rápidos, teclado y mando con vibración."),
            ("Mods y editor", "Paquetes de texturas HD, traducciones y un editor de jugadores, supertécnicas, tiendas y partidos."),
            ("Un lanzador completo", "Partidas guardadas con copias de seguridad automáticas, logros, galería, reproductor de música, actualizaciones y presencia de Discord."),
        ],
        "games_h": "Juegos compatibles",
        "games": "<b>Inazuma Eleven 2: Tormenta de Fuego y Ventisca Eterna</b> (cartuchos franceses «Tempête de Feu / Tempête de Glace» y europeos en inglés «Firestorm / Blizzard») e <b>Inazuma Eleven</b> (cartuchos francés, inglés e italiano): las versiones francesas se han jugado hasta los créditos y el posjuego; las europeas y la italiana ejecutan el mismo programa y están probadas. Interfaz en inglés, francés, italiano y japonés.",
        "how_h": "Cómo funciona",
        "how": [
            "Descarga el lanzador para Windows 10/11, Linux o macOS.",
            "Indícale el archivo .nds volcado desde tu propio cartucho de Inazuma Eleven.",
            "El lanzador compila el juego para tu ordenador (unos minutos, una sola vez) y ya puedes jugar.",
        ],
        "legal": "IE Recomp no contiene datos del juego ni descarga nunca ninguno: necesitas tu propio cartucho. Es un proyecto de fans, sin relación con LEVEL-5 ni Nintendo.",
        "faq_h": "Preguntas",
        "faq": [
            ("¿Puedo jugar a Inazuma Eleven 2 en PC?", "Sí: IE Recomp ejecuta Inazuma Eleven 2 Tormenta de Fuego y Ventisca Eterna de forma nativa en Windows, Linux y macOS, a partir de tu propio cartucho de Nintendo DS."),
            ("¿Es un emulador?", "No. Es una recompilación estática: el código de la DS se traduce a C++ nativo y se compila para tu ordenador, lo que permite alcanzar HD, pantalla panorámica y 60 fps."),
            ("¿Incluye el juego o una ROM?", "No. IE Recomp no contiene ningún archivo del juego. Vuelcas tu propio cartucho y el lanzador construye el juego a partir de él."),
            ("¿Es Inazuma Eleven Re?", "No. Inazuma Eleven Re es el remake oficial de LEVEL-5. IE Recomp es una adaptación no oficial hecha por fans de los juegos originales de DS."),
            ("¿Es gratis?", "Sí, gratuito y de código abierto (MIT), sin anuncios ni cuenta."),
            ("¿Funciona en Linux o Mac?", "Sí, ambos están probados. Linux: AppImage o tar.xz, con el compilador de C++ del sistema (probado en Fedora). macOS: un archivo .dmg para macOS 11 o posterior, probado en Apple Silicon; los Mac Intel también deberían funcionar. La guía del jugador tiene una sección para cada sistema."),
            ("¿Habrá versión para iOS?", "No en la App Store: las normas de Apple impiden la recompilación estática sin distribuir código del juego. Solo se planteará una versión para iOS mediante instalación externa (sideloading), después de Android y de Inazuma Eleven 3 (3DS)."),
        ],
        "footer": "IE Recomp, proyecto de fans no oficial de NassCT y colaboradores. Inazuma Eleven es una marca de LEVEL-5. Sin relación con LEVEL-5 ni Nintendo.",
    },
    "it": {
        "path": "it/",
        "locale": "it_IT",
        "label": "Italiano",
        "short": "IT",
        "lang_label": "Lingue",
        "title": "Inazuma Eleven Recomp: Inazuma Eleven 2 su PC (IE Recomp)",
        "description": "Gioca a Inazuma Eleven 2 Tempesta di Fuoco e Bufera di Neve su PC (Windows, Linux, macOS): 3D HD, schermo panoramico, 60 fps e mod. Gratis, dalla tua cartuccia.",
        "nav": ["Scarica", "Come funziona", "Domande", "Discord"],
        "h1": "Inazuma Eleven 2 e Inazuma Eleven, nativi su PC",
        "lead": "IE Recomp ricostruisce i giochi Nintendo DS per Windows, Linux e macOS dalla tua cartuccia: 3D più nitido fino al 4K, schermo panoramico, 60 fps, controller, mod e salvataggi rapidi. Gratis, open source e non ufficiale.",
        "download": "Scarica il launcher",
        "source": "Codice sorgente su GitHub",
        "caption": "Inazuma Eleven 2 in IE Recomp: 3D ×4, schermo panoramico 16:9, testo HD.",
        "features_h": "Cosa offre",
        "features": [
            ("HD e schermo panoramico", "Il 3D renderizzato fino a ×10 (quasi 4K), schermo panoramico 16:9 e 21:9, anti-aliasing e filtro (SMAA, FXAA, FSR 1), testo HD nitido."),
            ("Gioco fluido", "Il 3D a 60 fps, avanzamento rapido, riavvolgimento, salvataggi rapidi, tastiera e controller con vibrazione."),
            ("Mod ed editor", "Pacchetti di texture HD, traduzioni e un editor per giocatori, tecniche speciali, negozi e partite."),
            ("Un vero launcher", "Salvataggi con copie di backup automatiche, obiettivi, galleria, lettore musicale, aggiornamenti e stato su Discord."),
        ],
        "games_h": "Giochi supportati",
        "games": "<b>Inazuma Eleven 2: Tempesta di Fuoco e Bufera di Neve</b> (cartucce francesi «Tempête de Feu / Tempête de Glace» ed europee in inglese «Firestorm / Blizzard») e <b>Inazuma Eleven</b> (cartucce francese, inglese e italiana): le versioni francesi sono state giocate fino ai titoli di coda e al post-partita; quelle europee e quella italiana eseguono lo stesso programma e sono testate. Interfaccia in inglese, francese, italiano e giapponese.",
        "how_h": "Come funziona",
        "how": [
            "Scarica il launcher per Windows 10/11, Linux o macOS.",
            "Indica il file .nds estratto dalla tua cartuccia di Inazuma Eleven.",
            "Il launcher compila il gioco per il tuo PC (pochi minuti, una sola volta), poi puoi giocare.",
        ],
        "legal": "IE Recomp non contiene dati del gioco e non ne scarica mai: serve la tua cartuccia. È un progetto amatoriale, non affiliato a LEVEL-5 né a Nintendo.",
        "faq_h": "Domande",
        "faq": [
            ("Posso giocare a Inazuma Eleven 2 su PC?", "Sì: IE Recomp fa girare Inazuma Eleven 2 Tempesta di Fuoco e Bufera di Neve in modo nativo su Windows, Linux e macOS, a partire dalla tua cartuccia DS."),
            ("È un emulatore?", "No. È una ricompilazione statica: il codice del DS viene tradotto in C++ nativo e compilato per il tuo PC, rendendo possibili l'HD, lo schermo panoramico e i 60 fps."),
            ("Include il gioco o una ROM?", "No. IE Recomp non contiene alcun file del gioco. Estratti i dati dalla tua cartuccia, il launcher costruisce il gioco a partire da essa."),
            ("È Inazuma Eleven Re?", "No. Inazuma Eleven Re è il remake ufficiale di LEVEL-5. IE Recomp è un porting non ufficiale creato dai fan dei giochi DS originali."),
            ("È gratis?", "Sì, gratuito e open source (MIT), senza pubblicità né account."),
            ("Funziona su Linux o Mac?", "Sì, entrambi sono testati. Linux: AppImage o tar.xz, con il compilatore C++ di sistema (testato su Fedora). macOS: un file .dmg per macOS 11 o successivo, testato su Apple silicon; dovrebbero funzionare anche i Mac Intel. La guida del giocatore dedica una sezione a ciascuno."),
            ("Ci sarà una versione per iOS?", "Non sull'App Store: le regole di Apple impediscono la ricompilazione statica senza distribuire il codice del gioco. Una versione iOS sarà presa in considerazione solo tramite sideloading, dopo Android e Inazuma Eleven 3 (3DS)."),
        ],
        "footer": "IE Recomp, progetto amatoriale non ufficiale di NassCT e collaboratori. Inazuma Eleven è un marchio di LEVEL-5. Non affiliato a LEVEL-5 né a Nintendo.",
    },
    "de": {
        "path": "de/",
        "locale": "de_DE",
        "label": "Deutsch",
        "short": "DE",
        "lang_label": "Sprachen",
        "title": "Inazuma Eleven Recomp: Inazuma Eleven 2 am PC (IE Recomp)",
        "description": "Spiele Inazuma Eleven 2 Feuersturm und Eissturm nativ am PC (Windows, Linux, macOS): HD-3D, Breitbild, 60 fps, Mods. Kostenlos, von deinem eigenen DS-Modul.",
        "nav": ["Download", "So funktioniert's", "Fragen", "Discord"],
        "h1": "Inazuma Eleven 2 und Inazuma Eleven, nativ auf dem PC",
        "lead": "IE Recomp baut die Nintendo-DS-Spiele aus deinem eigenen Modul nativ für Windows, Linux und macOS neu: schärferes 3D bis 4K, Breitbild, 60 fps, Controller, Mods und Schnellspeicherungen. Kostenlos, Open Source und inoffiziell.",
        "download": "Launcher herunterladen",
        "source": "Quellcode auf GitHub",
        "caption": "Inazuma Eleven 2 in IE Recomp: 3D ×4, Breitbild 16:9, HD-Text.",
        "features_h": "Was du bekommst",
        "features": [
            ("HD und Breitbild", "3D-Darstellung bis ×10 (nahezu 4K), 16:9- und 21:9-Breitbild, Kantenglättung und Upscaling (SMAA, FXAA, FSR 1), gestochen scharfer HD-Text."),
            ("Flüssiges Spielen", "3D mit 60 fps, Vorspulen, Zurückspulen, Schnellspeicherungen, Tastatur und Controller mit Vibration."),
            ("Mods und Editor", "HD-Texturpakete, Übersetzungen sowie ein Editor für Spieler, Spezialtechniken, Läden und Spiele."),
            ("Ein echter Launcher", "Spielstände mit automatischen Sicherungen, Erfolge, Galerie, Musikplayer, Updates und Discord Rich Presence."),
        ],
        "games_h": "Unterstützte Spiele",
        "games": "<b>Inazuma Eleven 2: Feuersturm und Eissturm</b> (französische „Tempête de Feu / Tempête de Glace“- und europäische englische „Firestorm / Blizzard“-Module) sowie <b>Inazuma Eleven</b> (französisches, englisches und italienisches Modul): Die französischen Versionen wurden bis zum Abspann und im Post-Game durchgespielt; die europäischen und die italienische Version nutzen dasselbe Programm und sind getestet. Oberfläche auf Englisch, Französisch, Italienisch und Japanisch.",
        "how_h": "So funktioniert's",
        "how": [
            "Lade den Launcher für Windows 10/11, Linux oder macOS herunter.",
            "Wähle die .nds-Datei aus, die du von deinem eigenen Inazuma-Eleven-Modul ausgelesen hast.",
            "Der Launcher kompiliert das Spiel einmalig für deinen PC (wenige Minuten), danach kannst du spielen.",
        ],
        "legal": "IE Recomp enthält keinerlei Spieldaten und lädt niemals welche herunter: Du brauchst dein eigenes Modul. Es ist ein Fanprojekt, nicht verbunden mit LEVEL-5 oder Nintendo.",
        "faq_h": "Fragen",
        "faq": [
            ("Kann ich Inazuma Eleven 2 auf dem PC spielen?", "Ja: IE Recomp führt Inazuma Eleven 2 Feuersturm und Eissturm nativ unter Windows, Linux und macOS aus, auf Basis deines eigenen DS-Moduls."),
            ("Ist das ein Emulator?", "Nein. Es handelt sich um eine statische Neukompilierung: Der DS-Code wird in natives C++ übersetzt und für deinen PC kompiliert — so werden HD, Breitbild und 60 fps möglich."),
            ("Sind das Spiel oder eine ROM enthalten?", "Nein. IE Recomp enthält keine Spieldateien. Du liest dein eigenes Modul aus und der Launcher baut das Spiel daraus."),
            ("Ist das Inazuma Eleven Re?", "Nein. Inazuma Eleven Re ist das offizielle Remake von LEVEL-5. IE Recomp ist eine inoffizielle Fan-Portierung der ursprünglichen DS-Spiele."),
            ("Ist es kostenlos?", "Ja, kostenlos und Open Source (MIT), ohne Werbung und ohne Konto."),
            ("Läuft es unter Linux oder auf dem Mac?", "Ja, beide sind getestet. Linux: AppImage oder tar.xz mit dem C++-Compiler des Systems (getestet unter Fedora). macOS: eine .dmg-Datei ab macOS 11, getestet auf Apple Silicon; Intel-Macs sollten ebenfalls laufen. Der Spielguide enthält für beide Systeme eine eigene Anleitung."),
            ("Wird es eine iOS-Version geben?", "Nicht im App Store: Apples Regeln verhindern statische Neukompilierung, ohne Spielcode mitzuliefern. Eine iOS-Version kommt nur per Sideloading infrage, erst nach Android und Inazuma Eleven 3 (3DS)."),
        ],
        "footer": "IE Recomp, ein inoffizielles Fanprojekt von NassCT und Mitwirkenden. Inazuma Eleven ist eine Marke von LEVEL-5. Nicht verbunden mit LEVEL-5 oder Nintendo.",
    },
    "ja": {
        "path": "ja/",
        "locale": "ja_JP",
        "label": "日本語",
        "short": "JA",
        "lang_label": "言語",
        "title": "Inazuma Eleven Recomp：イナズマイレブン2をPCで（IE Recomp）",
        "description": "イナズマイレブン2 ファイア・ブリザードをPC（Windows・Linux・macOS）でネイティブ実行：HD 3D、ワイドスクリーン、60 fps、MOD対応。自分のDSカートリッジから無料で遊べます。",
        "nav": ["ダウンロード", "使い方", "よくある質問", "Discord"],
        "h1": "イナズマイレブン2とイナズマイレブンを、PCでネイティブに",
        "lead": "IE Recompは、あなた自身のカートリッジからニンテンドーDS作品をWindows・Linux・macOS向けに再構築します。4K相当のくっきりした3D、ワイドスクリーン、60 fps、コントローラー、MOD、クイックセーブに対応。無料・オープンソースの非公式プロジェクトです。",
        "download": "ランチャーをダウンロード",
        "source": "GitHubのソースコード",
        "caption": "IE Recompで動作するイナズマイレブン2：3D ×4、ワイドスクリーン 16:9、HDテキスト。",
        "features_h": "主な特徴",
        "features": [
            ("HD画質とワイドスクリーン", "最大×10（4K相当）の3D解像度、16:9・21:9ワイドスクリーン、アンチエイリアシングやアップスケーリング（SMAA・FXAA・FSR 1）、くっきりしたHDテキスト。"),
            ("快適なプレイ", "60 fpsの3D描画、早送り、巻き戻し、クイックセーブ、キーボード操作、振動対応のコントローラー。"),
            ("MODとエディター", "HDテクスチャパックや翻訳MODに対応し、選手・必殺技・ショップ・試合を編集できるエディターを内蔵。"),
            ("本格的なランチャー", "自動バックアップ付きセーブデータ、実績、ギャラリー、音楽プレイヤー、アップデート機能、Discord Rich Presence。"),
        ],
        "games_h": "対応ゲーム",
        "games": "<b>イナズマイレブン2 脅威の侵略者 ファイア・ブリザード</b>（フランス版「Tempête de Feu / Tempête de Glace」および欧州英語版「Firestorm / Blizzard」カートリッジ）と<b>イナズマイレブン</b>（フランス版・欧州英語版・イタリア版カートリッジ）：フランス版はエンディングからクリア後までプレイ済み、欧州英語版とイタリア版も同じプログラムで動作しテスト済みです。インターフェースは英語・フランス語・イタリア語・日本語に対応しています。",
        "how_h": "使い方",
        "how": [
            "Windows 10/11・Linux・macOS向けのランチャーをダウンロードします。",
            "自分のイナズマイレブンのカートリッジから吸い出した.ndsファイルを指定します。",
            "ランチャーがPC向けにゲームを一度だけ構築します（数分程度）。完了したらすぐに遊べます。",
        ],
        "legal": "IE Recompにはゲームデータが一切含まれておらず、ダウンロードすることもありません。ご自身のカートリッジが必要です。本プロジェクトはファンによる非公式プロジェクトであり、株式会社レベルファイブ（LEVEL-5）および任天堂とは一切関係ありません。",
        "faq_h": "よくある質問",
        "faq": [
            ("イナズマイレブン2をPCで遊べますか？", "はい。IE Recompは、自分のDSカートリッジからイナズマイレブン2 ファイア・ブリザード（Firestorm / Blizzard）をWindows・Linux・macOS上でネイティブに実行します。"),
            ("エミュレーターですか？", "いいえ、静的再コンパイルです。DSのコードをネイティブC++に変換してPC向けにビルドするため、HD画質・ワイドスクリーン・60 fpsを実現できます。"),
            ("ゲーム本体やROMは含まれていますか？", "いいえ。IE Recompにゲームファイルは一切含まれていません。自分のカートリッジからデータを吸い出し、ランチャーがそれをもとにゲームを構築します。"),
            ("「イナズマイレブン RE」と同じものですか？", "いいえ。「イナズマイレブン RE」はレベルファイブによる公式リメイク作品です。IE Recompは原作DS版の非公式ファン移植プロジェクトです。"),
            ("無料ですか？", "はい。完全無料のオープンソース（MITライセンス）で、広告もアカウント登録も不要です。"),
            ("LinuxやMacでも動きますか？", "はい、どちらもテスト済みです。LinuxはAppImageまたはtar.xzで、システムのC++コンパイラーを使用します（Fedoraでテスト済み）。macOSはmacOS 11以降向けの.dmgを提供し、Appleシリコンでテスト済みです（Intel Macでも動作する見込み）。プレイヤーガイドにそれぞれの手順があります。"),
            ("iOS版は出ますか？", "App Storeには出ません。Appleの規約により、ゲームコードを配布せずに静的再コンパイルを行うアプリは認められないためです。iOS版は、Android版とイナズマイレブン3（3DS）の後で、サイドローディングでのみ検討します。"),
        ],
        "footer": "IE RecompはNassCTおよび貢献者による非公式ファンプロジェクトです。イナズマイレブンは株式会社レベルファイブの商標です。レベルファイブおよび任天堂とは関係ありません。",
    },
}


def structured_data(lang: str, t: dict, url: str, version: str) -> str:
    page_url = url + t["path"]
    graph = [
        {
            "@type": "WebSite",
            "@id": url + "#website",
            "url": url,
            "name": "IE Recomp",
            "alternateName": ["ie-recomp", "Inazuma Eleven Recomp"],
            "inLanguage": list(TEXTS.keys()),
        },
        {
            "@type": "Organization",
            "@id": url + "#org",
            "name": "IE Recomp",
            "url": url,
            "logo": url + "media/logo.png",
            "sameAs": [REPO, ENGINE, DISCORD, DECOMPBUDDY, RECOMPLAUNCHER],
        },
        {
            "@type": ["SoftwareApplication", "VideoGame"],
            "@id": url + "#app",
            "name": "IE Recomp",
            "alternateName": ["ie-recomp", "Inazuma Eleven Recomp", "Inazuma Eleven 2 PC port"],
            "description": t["description"],
            "url": page_url,
            "applicationCategory": "GameApplication",
            "operatingSystem": "Windows 10, Windows 11, Linux, macOS",
            "softwareVersion": version,
            "downloadUrl": DOWNLOAD,
            "codeRepository": REPO,
            "license": "https://opensource.org/licenses/MIT",
            "isAccessibleForFree": True,
            "offers": {"@type": "Offer", "price": "0", "priceCurrency": "EUR"},
            "image": url + "media/compare-field-recomp.webp",
            "screenshot": [url + "media/" + p for p in PICTURES[1:]],
            "inLanguage": ["en", "fr", "it", "ja"],
            "gamePlatform": ["PC", "Windows", "Linux", "macOS"],
            "genre": ["Sports", "Role-playing game"],
            "publisher": {"@id": url + "#org"},
            "author": {"@type": "Person", "name": "NassCT", "url": "https://github.com/NassCT"},
        },
        {
            "@type": "FAQPage",
            "@id": page_url + "#faq",
            "inLanguage": lang,
            "mainEntity": [
                {"@type": "Question", "name": q, "acceptedAnswer": {"@type": "Answer", "text": a}}
                for q, a in t["faq"]
            ],
        },
    ]
    return json.dumps({"@context": "https://schema.org", "@graph": graph}, ensure_ascii=False, indent=1)


def language_switcher(lang: str, root: str) -> str:
    e = html.escape
    parts = []
    for code, entry in TEXTS.items():
        if code == lang:
            parts.append(f'<span class="cur" aria-current="page" lang="{code}">{e(entry["short"])}</span>')
        else:
            href = (root + entry["path"]) or "./"
            parts.append(
                f'<a href="{href}" hreflang="{code}" lang="{code}" title="{e(entry["label"])}">{e(entry["short"])}</a>'
            )
    return f'<span class="langs" aria-label="{e(TEXTS[lang]["lang_label"])}">{" / ".join(parts)}</span>'


def page(
    lang: str,
    url: str,
    version: str,
    google: str,
    bing: str,
    *,
    absolute_root: bool = False,
    noindex: bool = False,
) -> str:
    t = TEXTS[lang]
    e = html.escape
    here = url + t["path"]
    root = url if absolute_root else ("" if lang == "en" else "../")
    verify = ""
    if google:
        verify += f'<meta name="google-site-verification" content="{e(google)}">\n'
    if bing:
        verify += f'<meta name="msvalidate.01" content="{e(bing)}">\n'
    alternates = "".join(
        f'<link rel="alternate" hreflang="{l}" href="{url + TEXTS[l]["path"]}">\n' for l in TEXTS
    ) + f'<link rel="alternate" hreflang="x-default" href="{url}">\n'
    og_alt_locales = "".join(
        f'<meta property="og:locale:alternate" content="{TEXTS[l]["locale"]}">\n'
        for l in TEXTS
        if l != lang
    )
    robots = "noindex" if noindex else "index,follow,max-image-preview:large"
    features = "".join(f'<div class="card"><h3>{e(h)}</h3><p>{e(p)}</p></div>' for h, p in t["features"])
    how = "".join(f"<li>{e(s)}</li>" for s in t["how"])
    faq = "".join(f"<details><summary>{e(q)}</summary><p>{e(a)}</p></details>" for q, a in t["faq"])
    nav = t["nav"]
    switcher = language_switcher(lang, root)
    return f"""<!doctype html>
<html lang="{lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{e(t['title'])}</title>
<meta name="description" content="{e(t['description'])}">
<meta name="robots" content="{robots}">
<link rel="canonical" href="{here}">
{alternates}{verify}<meta property="og:type" content="website">
<meta property="og:site_name" content="IE Recomp">
<meta property="og:title" content="{e(t['title'])}">
<meta property="og:description" content="{e(t['description'])}">
<meta property="og:url" content="{here}">
<meta property="og:locale" content="{t['locale']}">
{og_alt_locales}<meta property="og:image" content="{url}media/og.png">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta name="twitter:card" content="summary_large_image">
<meta name="twitter:title" content="{e(t['title'])}">
<meta name="twitter:description" content="{e(t['description'])}">
<meta name="twitter:image" content="{url}media/og.png">
<meta name="theme-color" content="#06122b">
<link rel="icon" href="{root}media/logo.png">
<link rel="stylesheet" href="{root}style.css">
<script type="application/ld+json">
{structured_data(lang, t, url, version)}
</script>
</head>
<body>
<div class="wrap">
<header><img src="{root}media/logo.png" alt="IE Recomp logo"><b>IE Recomp</b>
<nav><a href="{DOWNLOAD}">{e(nav[0])}</a><a href="#how">{e(nav[1])}</a><a href="#faq">{e(nav[2])}</a><a href="{DISCORD}">{e(nav[3])}</a>{switcher}</nav></header>
<main>
<div class="hero">
<h1>{e(t['h1'])}</h1>
<p>{e(t['lead'])}</p>
<a class="btn" href="{DOWNLOAD}">{e(t['download'])} · v{e(version)}</a>
<a class="btn alt" href="{REPO}">{e(t['source'])}</a>
<img class="shot" src="{root}media/compare-field-recomp.webp" width="1280" height="720" alt="{e(t['caption'])}" fetchpriority="high">
<p class="cap">{e(t['caption'])}</p>
</div>
<section><h2>{e(t['features_h'])}</h2><div class="grid">{features}</div></section>
<section><h2>{e(t['games_h'])}</h2><p>{t['games']}</p>
<img class="shot" src="{root}media/launcher-home.webp" width="1280" height="800" alt="IE Recomp launcher" loading="lazy"></section>
<section id="how"><h2>{e(t['how_h'])}</h2><ol>{how}</ol><p class="note">{e(t['legal'])}</p>
<a class="btn" href="{DOWNLOAD}">{e(t['download'])}</a>
<a class="btn alt" href="{RECOMPLAUNCHER}">RecompLauncher</a> <a class="btn alt" href="{DECOMPBUDDY}">Decomp Buddy</a></section>
<section id="faq"><h2>{e(t['faq_h'])}</h2>{faq}</section>
</main>
<footer>{e(t['footer'])} · <a href="{REPO}">GitHub</a> · <a href="{ENGINE}">Engine</a> · <a href="{DISCORD}">Discord</a></footer>
</div>
</body>
</html>
"""


def sitemap(url: str, today: str) -> str:
    entries = []
    for lang, t in TEXTS.items():
        links = "".join(
            f'\n    <xhtml:link rel="alternate" hreflang="{l}" href="{url + TEXTS[l]["path"]}"/>' for l in TEXTS
        ) + f'\n    <xhtml:link rel="alternate" hreflang="x-default" href="{url}"/>'
        entries.append(
            f"  <url>\n    <loc>{url + t['path']}</loc>\n    <lastmod>{today}</lastmod>{links}\n  </url>"
        )
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">\n'
        + "\n".join(entries)
        + "\n</urlset>\n"
    )


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--url", required=True, help="the site's address, ending with /")
    ap.add_argument("--version", default="")
    a = ap.parse_args()
    url = a.url if a.url.endswith("/") else a.url + "/"
    version = a.version or "latest"
    out = Path(a.out)
    shutil.rmtree(out, ignore_errors=True)
    (out / "media").mkdir(parents=True)
    for t in TEXTS.values():
        if t["path"]:
            (out / t["path"]).mkdir(parents=True, exist_ok=True)
    for p in PICTURES:
        shutil.copy2(MEDIA / p, out / "media" / p)
    og = HERE / "og.png"
    if og.exists():
        shutil.copy2(og, out / "media" / "og.png")
    shutil.copy2(HERE / "style.css", out / "style.css")
    google = os.environ.get("GOOGLE_SITE_VERIFICATION", "").strip()
    bing = os.environ.get("BING_SITE_VERIFICATION", "").strip()
    for lang, t in TEXTS.items():
        (out / t["path"] / "index.html").write_text(page(lang, url, version, google, bing), encoding="utf-8")
    # The 404 page is served at any depth: its links point to the site's root.
    (out / "404.html").write_text(
        page("en", url, version, google, bing, absolute_root=True, noindex=True),
        encoding="utf-8",
    )
    for name in ("robots.txt", "llms.txt"):
        text = (HERE / name).read_text(encoding="utf-8")
        (out / name).write_text(text.replace("{{SITE_URL}}", url).replace("{{VERSION}}", version), encoding="utf-8")
    today = datetime.date.today().isoformat()
    (out / "sitemap.xml").write_text(sitemap(url, today), encoding="utf-8")
    key = os.environ.get("INDEXNOW_KEY", "").strip()
    if key:
        if not re.fullmatch(r"[A-Za-z0-9-]{8,128}", key):
            raise SystemExit("INDEXNOW_KEY: 8 to 128 letters, digits or dashes")
        (out / f"{key}.txt").write_text(key, encoding="utf-8")
    (out / ".nojekyll").write_text("", encoding="utf-8")
    print(f"site: {len(TEXTS)} pages for {url} (version {version})")


if __name__ == "__main__":
    main()
