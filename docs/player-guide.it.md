# Guida del giocatore

Come giocare a **Inazuma Eleven Recomp** una volta installato (installazione: vedi il [README](lang/README.it.md#come-giocare)). Anche in [inglese](player-guide.md), [francese](player-guide.fr.md) e [giapponese](player-guide.ja.md).

> Traduzione nuova, da rileggere: le correzioni di chi parla italiano sono benvenute. In caso di dubbio fa fede la [versione inglese](player-guide.md).

## I comandi

Ogni tasto e pulsante si può cambiare nel launcher (Impostazioni › Comandi: fai clic su un pulsante del DS disegnato, poi premi il tasto o il pulsante del controller da assegnargli) o nel menu di pausa del gioco (pagina Comandi). Entrambi leggono e scrivono lo stesso file, `ie2firestorm.ini` (`ie2blizzard.ini` per Blizzard); il launcher scrive il file di ogni versione del gioco. Esc annulla l’attesa; un tasto già usato da un’altra azione passa alla nuova (quell’azione riceve il tasto sostituito). La scelta **Icone dei pulsanti** (Auto, Xbox, PlayStation, Nintendo, Tastiera) imposta anche le icone del menu di pausa.

### Tastiera

I tasti sono assegnati per **posizione** sulla tastiera: la tabella indica le lettere di una tastiera francese AZERTY; su una tastiera QWERTY (anche quella italiana) le stesse posizioni sono W A S D, Q E e Z X C V. Il launcher e il menu di pausa mostrano i nomi della tua tastiera.

| DS | Tasto (AZERTY) | Stessa posizione su QWERTY |
|---|---|---|
| Croce direzionale | Z Q S D, o le frecce | W A S D |
| A | V | V |
| B | C | C |
| X | X | X |
| Y | W | Z |
| L | A | Q |
| R | E | E |
| Start | Invio | Invio |
| Select | Maiusc (sinistro o destro) o Backspace | gli stessi |

Il **tasto sinistro del mouse** tocca lo schermo inferiore (lo stilo).

| Scorciatoia | Tasto |
|---|---|
| Menu di pausa (impostazioni, savestate, obiettivi) | Esc |
| Pausa senza menu (premi due volte velocemente: blocca l’immagine) | P |
| Avanti veloce (tenuto / on-off) | Tab / F2 |
| A automatico, per scorrere i messaggi (tenuto / on-off) | F / F3 |
| Riavvolgi (tenuto) | R |
| Savestate: salva / carica | F5 / F9 |
| Savestate: slot precedente / successivo (da 1 a 5) | F6 / F7 |
| Screenshot | F12 |
| Schermo intero | F11 |
| Scambia gli schermi | F4 |

### Gamepad

I pulsanti seguono la loro **posizione**, come su un controller Nintendo: A del DS = pulsante destro, B = in basso, X = in alto, Y = a sinistra. L e R sono i dorsali, Start e Select i pulsanti Start e Back, la croce e la levetta sinistra muovono. La **levetta destra** muove un cursore dello stilo sullo schermo inferiore (premi la levetta sinistra per tenere premuto e trascinare, la levetta destra per un tocco breve; levetta, velocità e accelerazione si regolano in Impostazioni › Comandi). Il **grilletto destro** fa avanzare veloce (tenuto premuto), il **grilletto sinistro** riavvolge (tenuto premuto), il pulsante Guide (Home) apre il menu di pausa.

## Le regioni

Il menu dei giochi, in alto, mostra una voce per gioco: *Inazuma Eleven*, e *Inazuma Eleven 2* con Fire Storm e Blizzard affiancati. Ogni voce indica la regione e la lingua della cartuccia che hai dato (FR, EU · English, IT...), riconosciute dal file stesso. «Aggiungi una cartuccia», in fondo al menu (scegliere una versione che non ha ancora la sua cartuccia fa lo stesso), elenca le cartucce accettate da ogni gioco, poi riconosce il file scelto e lo mette sotto la versione giusta: una Firestorm europea scelta dalla metà Blizzard viene aggiunta come Firestorm, e il launcher lo dice. Se hai dato un gioco in due regioni, dei piccoli badge (FR, EU·EN) accanto al suo nome passano dall'una all'altra, nel menu e nella home. Il gioco viene poi preparato nella home, con il suo avanzamento e un pulsante Annulla, esattamente come per la tua prima cartuccia; Annulla si ferma subito e non aggiunge nulla. Impostazioni › Schermo e Comandi cambiano sempre la versione a cui giochi.

Ogni regione di un gioco è una versione a sé: la *Tempête de Feu* francese (`BEEF`) e la *Firestorm* europea (`BEEP`) possono stare una accanto all’altra, ciascuna con le proprie impostazioni, salvataggi, mod e immagini. Un piccolo badge (FR, EU, IT, JP) accanto al nome del gioco indica quella in uso, nella barra del titolo, nella home e nelle schede Salvataggi, Galleria, Mod e Musica. Le cartucce europee di un gioco leggono i salvataggi l’una dell’altra (la scheda Salvataggi li elenca con la loro regione). L’*Inazuma Eleven* giapponese (`YEEJ`) è riconosciuto ma non ancora supportato: il launcher lo dice e non lo conserva. L’editor dei salvataggi e l’editor modificano solo le regioni il cui formato è verificato (oggi le cartucce francesi); le altre sono mostrate in sola lettura.

## Salvataggi e savestate

- **Il salvataggio del gioco** è quello che fai nel gioco, come su DS. È conservato nella tua cartella dei dati (`saves/`) e sopravvive agli aggiornamenti. Il launcher copia i tuoi salvataggi in `backups/` prima di ogni partita.
- **Una nuova partita** senza perdere i salvataggi: «Nuova partita» nella home o nella scheda Salvataggi fa ripartire il gioco dall’inizio in un nuovo file di salvataggio; gli altri salvataggi restano come sono.
- **I savestate** (F5 / F9, o il menu di pausa) congelano il gioco in qualsiasi momento. Funzionano solo con la versione del gioco che li ha creati: dopo un aggiornamento il gioco dice che uno slot viene «da un’altra build» e riparti dal salvataggio del gioco. Usali come comodità, non come unico salvataggio.
- **Nella scheda Salvataggi**: «Cartella dei salvataggi» apre la cartella; «Salvataggi eliminati» elenca i salvataggi che hai eliminato (sono conservati in `saves/deleted/`) e ne ripristina uno con il suo nome e i suoi obiettivi, mai sopra un altro salvataggio; «Salvataggi rapidi» elenca i salvataggi rapidi della versione, raggruppati per gruppo di mod (ogni gruppo di mod che cambia i file del gioco ha i propri slot), con immagine, data e luogo, e li elimina (definitivamente, dopo una conferma).
- **Modificare un salvataggio** (Inazuma Eleven 2): il pulsante con i cursori di un salvataggio, nella scheda Salvataggi, cambia i suoi punti prestigio («Motivation» nel menu della versione francese), i punti amicizia («Amitié»), il numero di ogni oggetto (da 0 a 99; gli oggetti della storia e le chiavi sono mostrati ma non modificati) e il livello di ogni giocatore (da 1 a 99, con l’esperienza all’inizio di quel livello). Prima chiudi il gioco. Prima di ogni modifica una copia del salvataggio va in `backups/`, e «Ripristina la versione precedente» la rimette. Nomi e livelli richiedono il gioco preparato (la cartuccia copiata). I salvataggi di Inazuma Eleven 1 non si possono ancora modificare, né quelli di una regione il cui formato non è ancora verificato (le cartucce europee e italiana): l’editor li mostra in sola lettura, con una nota.
- **Riavvolgi** (R tenuto, o il grilletto sinistro sul controller) torna indietro fino a 30 secondi (menu di pausa: Generale).

## La galleria

La scheda Galleria mostra i tuoi screenshot (F12 nel gioco). Con più versioni, puoi filtrarli per versione. Un doppio clic (o Invio, A) ne mostra uno in grande: le frecce, ← → o LB / RB passano al precedente e al successivo. «Copia» (Spazio, X) mette l’immagine negli appunti, per incollarla in un messaggio; «Elimina» la mette da parte, ed «Eliminati» la ripristina.

## L’immagine

Nel launcher (Impostazioni › Schermo, usate al prossimo avvio) o nel menu di pausa (Esc durante il gioco, pagina Schermo, applicate subito): entrambi mostrano le stesse impostazioni, ognuna con una frase che dice cosa fa.

- **Risoluzione 3D**: prende il nome dalla dimensione di ogni schermo: DS originale (256 × 192, ×1), poi 512 × 384 (×2, predefinita), 768 × 576 (×3), 1024 × 768 (×4), 1536 × 1152 (×6), 2048 × 1536 (×8) e 2560 × 1920 (×10), più una scelta facoltativa **Auto** che sceglie durante il gioco la risoluzione più alta che il tuo processore regge a piena velocità (fino a ×8). Più è alta, più è nitida; oltre 1024 × 768 serve un processore con più core. **Se il gioco rallenta, abbassala per prima.**
- **3D a 60 fps** (fotogrammi intermedi, prototipo): il 3D si muove a 60 fotogrammi al secondo invece di 30, con un fotogramma di ritardo. Solo sopra DS originale.
- **Texture levigate**: ammorbidisce i pixel delle immagini sul 3D, cosa che il DS non faceva. Solo sopra DS originale.
- **Schermo panoramico**: Auto (predefinito), 16:9, 21:9 o No. Auto sceglie in base alla forma del tuo schermo: 21:9 su uno schermo ultralargo, 16:9 su uno schermo 16:9 o 16:10, No su uno schermo 4:3. Attivo, la finestra è larga: uno schermo grande, l'altro piccolo sopra, e il 3D allargato per riempirla (sperimentale, vedi i limiti più sotto). Sposta lo schermo piccolo con il tasto destro del mouse, cambiane la dimensione con la rotellina e fai doppio clic con il tasto destro per riportarlo alla posizione e alla dimensione iniziali. Il mouse tocca tutto lo schermo inferiore allargato.
- **Disposizione degli schermi** (quando lo schermo panoramico è disattivato): Ibrida (lo schermo inferiore grande accanto ai due piccoli), Sovrapposti come sul DS, Affiancati, Schermo singolo. F4 scambia i due schermi.
- **Filtro dello schermo**: Pixel (pixel quadrati e netti), Morbido, Nitido (netto e regolare a ogni dimensione) o LCD (la griglia dello schermo del DS).
- **Renderer**: Auto è la scelta giusta. Direct3D 12 e Vulkan aggiungono i **Bordi levigati (anti-aliasing)**: SMAA è più nitido, FXAA pesa meno sulla GPU; e l’**Upscaling (FSR 1)**: ingrandisce una risoluzione più bassa fino alla tua finestra, più veloce, un po’ più morbido.

Il **testo HD** (« HD text (choose a font) » o « Texte HD (police au choix) » nella scheda Mod, secondo la cartuccia) è un mod incluso con *Inazuma Eleven 2*. Di base non sostituisce niente: la sua opzione resta su «Le lettere del gioco (invariate)», il testo del DS così com’è. Per un testo nitido, scegli un carattere nelle sue opzioni (menu di pausa, Impostazioni › Mod), Atkinson Hyperlegible o Rubik: il testo del gioco viene allora ridisegnato con quel carattere alla risoluzione della finestra, allo stesso posto, con una risoluzione 3D superiore a 1. Le lettere che il carattere non ha (kana, kanji) restano come le disegna il gioco.

### I limiti

- **Il 3D è disegnato dal processore**, non dalla scheda grafica, qualunque sia l’API. Il suo costo cresce con il quadrato della risoluzione: ×4 disegna 16 volte i pixel di ×1, ×8 64 volte. Sul PC dello sviluppatore un fotogramma richiedeva circa 4 ms a ×1 e 11 ms a ×4 (un fotogramma ha 16,7 ms). Quasi 4K (×10) ne disegna 100 volte tanti.
- **Sulla scheda grafica**: SMAA, FXAA e FSR 1 girano lì e costano poco, ma solo con Vulkan o Direct3D 12 (il renderer Auto ne sceglie uno quando il PC lo ha; con Direct3D 11 o OpenGL restano spenti). Ammorbidiscono solo il 3D: l’interfaccia e il testo non cambiano. FXAA e FSR 1 ammorbidiscono anche le texture in pixel art (volti, divise); SMAA le tocca meno. FSR 1 sostituisce il filtro.
- **Solo sopra ×1**: texture levigate, 3D a 60 fps, testo HD e texture HD non fanno nulla a ×1, la risoluzione del DS.
- **Il 3D panoramico è sperimentale.** Si allarga solo il 3D; il 2D (menu, riquadri dei dialoghi, interfaccia, la mappa dello schermo superiore) resta in 4:3 al centro, con i suoi sfondi prolungati ai lati, e il 2D vicino ai bordi può risultare tagliato o stirato. Il gioco non disegna ciò che crede fuori dallo schermo: personaggi e oggetti oltre la sua vista 4:3 mancano ai lati e compaiono quando vi entrano, e lo scenario può interrompersi (un angolo nero in una strada a 21:9). Gli schermi senza 3D restano in 4:3. Le partite non sono state controllate da vicino: i giocatori fuori dalla vista 4:3 non vengono disegnati. L’immagine più larga costa anche più processore (un terzo di 3D in più a 16:9, tre quarti in più a 21:9).

## Lo sfondo della home

Le immagini del launcher vengono dalla tua cartuccia: il menu dei giochi mostra l’icona di ogni versione (quella del menu del DS), la home un’immagine del finale. Per mettere una tua immagine dietro la home, copiala nella cartella `backgrounds` della cartella dei dati del launcher (Impostazioni, Cartelle, Dati del giocatore; su Windows `%APPDATA%\IE Recomp\backgrounds`), con il nome della versione: `ie2firestorm` per Fire Storm, `ie2blizzard` per Blizzard (le altre regioni: `ie2firestorm-en`, `ie2blizzard-en`, `ie1`, `ie1en`, `ie1it`), in `.png`, `.jpg` o `.webp` (per esempio `%APPDATA%\IE Recomp\backgrounds\ie1it.webp`). Compare al prossimo avvio del launcher, o quando cambi versione. Elimina il file per riavere l’immagine del finale. L’immagine resta sul tuo PC.

## Discord

Con l’app Discord aperta sullo stesso PC, il tuo profilo può mostrare che stai giocando: il capitolo, il livello della tua squadra, dove sei (la regione, come Tokyo, e il luogo), se stai esplorando, se sei in partita (con il punteggio) o se guardi una scena. Su Internet non va nulla oltre a ciò che Discord stesso mostra. È sempre attivo; senza l’app Discord aperta, non viene mostrato nulla.

## Le mod

La scheda Mod installa le mod («Installa una mod», oppure trascina una cartella o un `.zip` sulla finestra), le attiva e disattiva e ne cambia l’ordine; una mod installata parte disattivata. Le opzioni di una mod, se ne ha, sono nel menu di pausa del gioco (Impostazioni › Mod). Le mod incluse nel gioco (come il testo HD) sono indicate con «Inclusa nel gioco»: si possono disattivare, non disinstallare, e il launcher rimette la loro cartella se viene cancellata. Per crearne una, [la tua prima mod in 5 minuti](https://github.com/NassCT/ie-recomp-engine/blob/main/docs/modding/MODS.md#your-first-mod-in-5-minutes) (in inglese) va da una cartella vuota a una mod installata e verificata.

Le mod attivate sono numerate nel loro ordine di caricamento: quando due mod sostituiscono lo stesso file, il gioco prende l’ultima. Entrambe mostrano allora «Conflitto», e la pagina della mod elenca i file e dice quale versione viene usata; «Prima» e «Dopo» cambiano l’ordine. «Disinstallate» ripristina una mod che hai disinstallato (o la versione precedente sostituita da un aggiornamento), disattivata.

Anche una traduzione del testo del gioco è una mod: una volta installata, sceglila in Impostazioni, Lingua, «Testo del gioco» (una traduzione alla volta).

## L’editor

La scheda Editor cambia i giocatori (nomi, soprannome nella ricerca giocatori, ruolo, elemento, PF, PT, statistiche, tecniche speciali), le tecniche speciali (PT, potenza, elemento), le squadre (nome, capitano, modulo, divise, scarpe e guanti, giocatori e numeri di maglia), l’avversario di ogni partita della storia, gli oggetti (prezzo, cosa restituisce una bevanda o un cibo) e cosa vende ogni negozio, dalla tua cartuccia; prima prepara il gioco. «Salva» tiene le modifiche come mod «Editor» e la attiva: disattivala nella scheda Mod per giocare il gioco com’era. La mod contiene solo le tue modifiche, quindi puoi condividerla. Le modifiche si vedono al prossimo avvio del gioco. Per ora l’editor modifica le cartucce francesi; per le altre regioni indica che non conosce ancora le loro tabelle.

## Le impostazioni del launcher

Impostazioni › Launcher sceglie cosa fa il launcher quando il gioco parte: resta aperto, si riduce (ricompare quando il gioco si chiude) o si chiude. Disattiva anche la ricerca automatica degli aggiornamenti (il launcher cerca allora solo quando lo chiedi, in Novità o Impostazioni › Aggiornamenti). «Prepara di nuovo il gioco» ricostruisce il gioco preparato dalla copia della tua cartuccia, come la prima volta, se il gioco si comporta male: salvataggi, mod e impostazioni restano come sono. Impostazioni › Riconoscimenti elenca i progetti su cui si basa IE Recomp e le loro licenze.

## Su Linux

> Testato su Fedora (KDE).

Il launcher funziona sui PC a 64 bit (x86-64). È costruito su Ubuntu 22.04, quindi funziona anche su sistemi più vecchi e sullo Steam Deck (SteamOS).

1. **Scaricare**: nella [pagina delle versioni](https://github.com/NassCT/ie-recomp/releases/latest), prendi `IE-Recomp-X.Y.Z-Linux-x64.AppImage` (un solo file) o `IE-Recomp-X.Y.Z-Linux-x64.tar.xz` (la stessa cosa in una cartella). Entrambi contengono il kit di gioco.
2. **Avviare**: rendi eseguibile l'AppImage (gestore di file: Proprietà › Permessi › «Consenti l'esecuzione del file come programma», oppure `chmod +x IE-Recomp-*.AppImage` in un terminale), poi aprila. Il tar.xz: estrailo dove vuoi e avvia `AppRun`.
3. **Il compilatore C++**: il gioco si prepara sul tuo computer con il compilatore C++ del sistema (`c++`, installato con g++); SDL3 è nel kit di gioco, non serve altro. Se manca, il launcher lo dice: installalo, poi «Riprova». Fedora: `sudo dnf install gcc-c++`; Debian, Ubuntu, Mint: `sudo apt install g++`; Arch: `sudo pacman -S gcc`.
4. **Aggiornamenti**: i file Linux sono portatili, quindi non si aggiornano mai da soli (Impostazioni › Aggiornamenti ha un pulsante verso la pagina delle versioni). Scarica la nuova versione e avviala al posto della vecchia: salvataggi e impostazioni restano.

Se l'AppImage non si apre e dice «No suitable fusermount binary found», installa FUSE 3 (il pacchetto `fuse3` della tua distribuzione), oppure prendi il tar.xz, che non ha bisogno di FUSE.

Salvataggi, impostazioni, mod e log, la copia della cartuccia e il gioco preparato sono in `~/.local/share/ie-recomp`, gli screenshot nella cartella `IE Recomp` della tua cartella Immagini (`~/Immagini/IE Recomp`). La presenza Discord funziona con l'app Discord, anche nelle versioni Flatpak e Snap.

## Su Mac

> Testato su un MacBook Air M1 (Apple silicon). I Mac Intel non sono ancora stati provati, ma dovrebbero funzionare.

Il launcher funziona sui Mac Apple silicon (M1 e successivi) e Intel, con macOS 11 (Big Sur) o più recente.

1. **Installare**: apri `IE-Recomp-Launcher-X.Y.Z-macOS-universal.dmg` (pagina delle versioni), poi trascina **Inazuma Eleven Recomp** nella cartella **Applicazioni**.
2. **Primo avvio**: l’app non è firmata da Apple, quindi macOS la blocca la prima volta («Apple non è riuscita a verificare…»). Fai clic su **Fine**, apri **Impostazioni di Sistema › Privacy e sicurezza**, scorri fino al messaggio su Inazuma Eleven Recomp e fai clic su **Apri comunque**, poi conferma con la tua password. Su macOS 14 e precedenti basta anche un clic destro sull’app, poi **Apri**. Dopo, si apre normalmente.
3. **Il compilatore di Apple**: il gioco si prepara sul tuo Mac con gli «strumenti da riga di comando» di Apple (gratuiti, circa 1 GB). Se mancano, macOS apre da solo una finestra per installarli: fai clic su **Installa**, aspetta la fine, poi «Riprova» nel launcher. Puoi anche installarli prima: nel Terminale, scrivi `xcode-select --install`.
4. **Aggiornamenti**: il gioco si aggiorna come altrove. Per il launcher, «Aggiorna» scarica la nuova immagine disco e la apre: trascina l’app in Applicazioni e sostituisci quella vecchia.

Se macOS dice che l’app «è danneggiata», è lo stesso blocco: nel Terminale, `xattr -dr com.apple.quarantine "/Applications/Inazuma Eleven Recomp.app"`, poi riaprila.

Salvataggi e impostazioni sono in `~/Library/Application Support/IE Recomp`, gli screenshot in `Immagini/IE Recomp`. Su un Mac, un savestate vale solo finché il gioco è aperto: salva nel gioco prima di uscire.

## In caso di problemi

| Problema | Cosa fare |
|---|---|
| Windows dice «PC protetto da Windows» | Il programma di installazione non è firmato. Fai clic su «Ulteriori informazioni», poi «Esegui comunque». |
| La cartuccia è rifiutata | IE Recomp accetta le cartucce elencate nel [README](lang/README.it.md#come-giocare) (`.nds`): *Inazuma Eleven 2* francese o europea, *Inazuma Eleven* francese, europea o italiana (quella giapponese è riconosciuta, non ancora supportata). Il launcher dice quale gioco e quale regione ha riconosciuto. Un file modificato o danneggiato è rifiutato. |
| «In attesa del suo kit di gioco» | La cartuccia è riconosciuta e conservata, ma il kit di gioco non costruisce ancora la sua regione. Le altre versioni restano giocabili; il launcher costruirà questa da solo appena un aggiornamento la porterà. |
| La preparazione non riesce | Fai clic su «Riprova». Il pulsante «Log» apre `logs/`: invia `preparation.log` con la segnalazione. |
| Il gioco è lento | Abbassa la risoluzione 3D (menu di pausa, Schermo), disattiva il 3D a 60 fps, chiudi gli altri programmi. |
| Nessun suono | Controlla il volume (menu di pausa: Audio) e l’uscita audio di Windows. |
| Un savestate non si carica dopo un aggiornamento | È normale: i savestate appartengono a una versione. Carica il salvataggio del gioco. |
| Linux: l'AppImage non si apre | Rendila eseguibile («Consenti l'esecuzione del file come programma», oppure `chmod +x`). Se dice «No suitable fusermount binary found», installa il pacchetto `fuse3` o prendi il tar.xz. |
| Linux: nessun compilatore C++ | Installa g++ ([Su Linux](#su-linux), passo 3), poi «Riprova». |
| Il gioco non parte proprio | Nel launcher, Impostazioni, Cartelle, Log apre la cartella dei log: c’è un file per sessione. Invia il più recente con la segnalazione. Se continua a non funzionare, prova Impostazioni, Launcher, «Prepara di nuovo il gioco». |

**Segnalare un bug**: «Segnala un bug», in basso a destra nel launcher (o Impostazioni › Avanzate), invia un titolo, cosa è successo, fino a 3 screenshot (trascinati, incollati o scelti) e l'ultimo registro del gioco al forum dei bug del server Discord; gioco, versioni e sistema sono già compilati. Se non si può inviare, «Salva la segnalazione» crea un .zip da pubblicare tu su Discord. Se te lo chiedono su Discord, attiva la **Modalità diagnostica** (Impostazioni › Avanzate) e gioca finché il bug non torna: il gioco scrive allora registri dettagliati. Impostazioni › Avanzate › Registri del gioco mostra i registri (gli ultimi 10 per gioco) da copiare, salvare o allegare a una segnalazione. **Non inviare mai la tua cartuccia né una copia del gioco.**

## Riconoscimenti

- Il motore di ricompilazione è partito da [ie3ogre-nds-recomp](https://github.com/matheus2x/ie3ogre-nds-recomp) di matheus2x (licenza MIT).
- [SDL 3](https://libsdl.org) (licenza zlib), [Dear ImGui](https://github.com/ocornut/imgui) (MIT), [ds-decomp](https://github.com/AetiasHax/ds-decomp) (`dsd`), AMD FidelityFX FSR 1, SMAA, i caratteri Kanit e Barlow Semi Condensed (SIL Open Font Licence), [Tauri](https://tauri.app) e React per il launcher. Le licenze complete sono nella cartella `licenses/` del kit di gioco; il launcher elenca ogni libreria che include, con la sua licenza, in Impostazioni › Riconoscimenti.
- *Inazuma Eleven* è una serie di LEVEL-5. IE Recomp è un progetto di fan non ufficiale, non affiliato a LEVEL-5 né a Nintendo. Non fornisce alcun dato del gioco: ti serve la tua cartuccia.
