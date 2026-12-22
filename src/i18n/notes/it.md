# Note di versione per i giocatori

Traduzione di en.md: stesse versioni, stesse voci, stessi titoli di sezione (tradotti). Le versioni precedenti alla 0.1.30 sono solo in inglese. Traduzione nuova: le correzioni di chi parla italiano sono benvenute.

## 0.1.33

### Aggiunte
- **Cinque nuove cartucce**: Inazuma Eleven (Spagna), Inazuma Eleven 2 Tempesta di Fuoco e Bufera di Neve (Italia), e Inazuma Eleven 2 Tormenta de Fuego e Ventisca Eterna (Spagna) ora si possono giocare, ognuna con la sua mod del testo HD.
- **Inazuma Eleven (Giappone) in anteprima**: ora si può giocare la cartuccia giapponese. Resta segnata «Anteprima» finché non sarà testata di più; i suoi salvataggi sono elencati ma non si possono ancora modificare.
- **Inazuma Eleven 3 (3DS) in arrivo**: la tua cartuccia viene riconosciuta e mostrata in anteprima; il gioco arriverà presto in una versione tutta sua.
- **Spagnolo e tedesco**: il launcher e il menu di pausa ora sono anche in spagnolo e in tedesco, sei lingue in tutto.
- **Schermo inferiore in una seconda finestra**: l'impostazione «Seconda finestra» apre lo schermo inferiore in una finestra a parte, da spostare su un altro monitor. F4 scambia i due schermi.
- **Limite a 30 fps**: il gioco mostra un fotogramma su due mentre il gioco, il suono e i comandi mantengono tutta la loro velocità. Utile con gli strumenti di generazione dei fotogrammi come Lossless Scaling.
- **Schermo panoramico 16:10**: una nuova scelta accanto a 16:9 e 21:9. Auto la sceglie sugli schermi di questa forma, come lo Steam Deck.
- **Benchmark delle prestazioni**: un pulsante nella pagina Schermo del menu di pausa misura le risoluzioni 3D da ×1 a ×4 per circa un minuto e consiglia la più alta che il tuo PC regge senza rallentare.
- **Schema dei comandi**: la pagina Comandi del menu di pausa mostra un DS. Fai clic su uno dei suoi pulsanti, poi premi il tasto o il pulsante da assegnare.
- **Obiettivi in RecompLauncher**: il gioco ora invia i suoi obiettivi a RecompLauncher.
- **Discord per Inazuma Eleven**: su tutte le cartucce di Inazuma Eleven, Discord mostra dove sei, la tua partita e il punteggio in diretta, come per Inazuma Eleven 2.
- **Editor dei salvataggi per Inazuma Eleven**: ora si possono modificare anche i salvataggi europei di Inazuma Eleven: punti, oggetti, livelli e impostazioni.
- **Tecniche nell'editor dei salvataggi**: cambia le sei tecniche imparate da ogni giocatore, in Inazuma Eleven e Inazuma Eleven 2.
- **L'editor del gioco su più cartucce**: le cartucce inglesi, italiane e spagnole di Inazuma Eleven e Inazuma Eleven 2 ora hanno l'editor del gioco.
- **Salvataggi modificati e importati segnati**: un salvataggio cambiato nell'editor mostra «Modificato», uno importato «Importato». Il segno resta per sempre, anche dopo il ripristino di una copia di sicurezza.
- **Il Mac su RecompLauncher e Quiver**: questi cataloghi ora possono installare il gioco su Mac.
- **Immagine più nitida su Mac**: FXAA, SMAA e AMD FSR 1 ora funzionano anche su Mac.
- **Schermi piccoli**: il launcher si adatta agli schermi fino a 1024 × 640, PC portatili da gioco compresi.
- **Segnalare un bug**: la finestra ora dice che le segnalazioni sono pubbliche nel canale #bugs del Discord e che il tuo nome utente è nascosto nei log inviati.

### Modifiche
- **Impostazioni più semplici**: otto pagine invece di tredici, niente chiesto due volte, e le impostazioni dell’immagine usate di rado ripiegate. Le copie di sicurezza comprendono ora sempre i salvataggi rapidi, nello spazio che scegli. Testo e pulsanti crescono con la finestra.
- **Titoli delle cartucce**: ogni gioco mostra in grande il titolo originale della sua cartuccia, con sotto, in piccolo, il nome di quell'edizione nella tua lingua quando è diverso. L'etichetta regione · lingua è sempre esatta, Ctrl K trova entrambi i nomi, e cambiare regione non passa mai da Firestorm a Blizzard.
- **Uno schermo panoramico più ampio**: i personaggi in 3D ai lati dell'immagine non spariscono più troppo presto, e le cartucce europee di Inazuma Eleven hanno lo schermo tattile allargato e la borsa nelle bande laterali.
- **3D più veloce ad alta risoluzione**: dal 3D ×2, il 3D è disegnato su un massimo di quattro core del processore; circa 2,6 volte più veloce a ×4.
- **Un launcher più leggero**: legge solo le parti della cartuccia che gli servono e ricorda quello che ha trovato, e le operazioni lunghe non bloccano più la sua finestra.
- **Primo avvio in inglese**: il launcher si apre in inglese finché non scegli la tua lingua nelle Impostazioni.
- **Sfondi presi dalla tua cartuccia**: il launcher non ha più sfondi integrati; usa un'immagine della tua cartuccia, o una tua immagine.
- **Più comodo con tastiera e controller**: la galleria si ingrandisce e si scorre con le frecce, le mod si riordinano con la tastiera e mostrano meglio i loro conflitti, e la pagina degli obiettivi mostra i tuoi punti.
- **Importazioni dei salvataggi controllate**: un salvataggio vuoto, rovinato o di un altro gioco viene rifiutato. I salvataggi di DeSmuME (.dsv) e delle flash card sono accettati.
- **Salvataggi di ogni versione**: i salvataggi della cartuccia in uso vengono per primi. Quelli creati con un’altra cartuccia (altra regione, o Tempesta di Fuoco con Bufera di Neve) sono elencati in « Altre versioni » e si avviano solo dopo un avviso, con un pulsante « Gioca comunque ». L’importazione di un salvataggio di un altro gioco indica la sua versione esatta. Anche l’importazione chiede prima, con « Importa comunque ». Entrambe le domande hanno la casella « Non mostrare più questo messaggio »; Impostazioni › Avanzate riattiva la domanda.
- **Impostazioni per tutti i giochi, o per un gioco**: le tue preferenze (comandi, icone dei pulsanti, lingua, volume, schermo intero, sincronizzazione verticale, schermo panoramico, filtro dello schermo, dimensione della finestra) ora sono le stesse in ogni gioco. Ciò che dipende dal PC o dal gioco (risoluzione 3D, anti-aliasing, FSR, levigatura delle texture, fotogrammi intermedi, motore di rendering, limite di fotogrammi, disposizione degli schermi) resta per gioco, uguale in tutte le sue versioni, così un gioco più pesante può tenere un 3D più basso. Ogni impostazione lo indica: « Tutti i giochi » o il nome del gioco.

### Correzioni
- **Editor del gioco e tecniche**: la nota « cambia il gioco per tutti i salvataggi » ora è in cima alla pagina, e le tecniche di un giocatore lì sono quelle che impara salendo di livello. Per cambiare quelle che conosce già nel tuo salvataggio, un pulsante apre l’editor del salvataggio su quel giocatore.
- **Etichette di regione** come « Tormenta de Fuego · ES »: non sono più tagliate nell’elenco dei salvataggi e nel menu dei salvataggi.
- **Scelta della cartuccia**: passare in fretta da una cartuccia all'altra, per esempio Tempête de Feu → Tempête de Glace → Tempête de Feu, a volte finiva su quella sbagliata. La cartuccia scelta è ora sempre quella mostrata e avviata.
- **Clic nel suono** quando il gioco recuperava il ritardo dopo un momento pesante, e un ritardo del suono più lungo all'avvio.
- **Una sottile linea accanto ai riquadri di dialogo** con lo schermo panoramico.
- **Menu di pausa con il controller**: B torna all'elenco delle pagine invece di chiudere il menu; premilo di nuovo per riprendere.
- **Falso «file mancante»** nella pagina «Troubleshoot» di RecompLauncher.
- **Nomi con accenti nei salvataggi**: i nomi con lettere come ñ, é o ü dei salvataggi europei sono mostrati correttamente.
- **Importare un salvataggio da emulatore**: la finestra di importazione mostra anche i salvataggi .dsv (DeSmuME); prima si potevano scegliere solo i file .sav.
- **Cartelle con accenti** (Windows): il gioco funziona quando il nome della sua cartella contiene lettere accentate o giapponesi.
- **Schermi da 120 a 240 Hz**: l'immagine resta fluida, senza tearing.
- **Log esportati**: il tuo nome utente ora è nascosto anche nei percorsi dei log del gioco esportati.
- **Un log del gioco che poteva riempire il disco** quando qualcosa andava storto nel gioco.
- **File delle impostazioni** scritti in modo sicuro: chiudere il gioco durante un salvataggio non lascia più un file rovinato.
- **Finestre una sopra l'altra**: Esc e B chiudono solo la finestra in primo piano, e le scorciatoie non agiscono più sulla pagina dietro.
- **Editor del gioco**: gli elenchi lunghi mostrano tutte le righe, non solo le prime 300.
- **Molte correzioni di stabilità** nel gioco e nel launcher: memoria, suono, operazioni in background e immagine.

## 0.1.32

### Aggiunte
- **Nomi delle tecniche in HD**: con un font HD scelto nella mod del testo HD, il nome mostrato sopra l'animazione 3D di una tecnica in partita è disegnato nitido alla risoluzione del 3D, come il resto del testo.
- **Impostazioni del gioco su RecompLauncher e Quiver**: la pagina del gioco in questi cataloghi mostra ora le sue impostazioni più utili.
- **macOS**: un launcher per Mac (macOS 11 o successivo), testato su Apple silicon; anche i Mac Intel dovrebbero funzionare. La guida del giocatore spiega il primo avvio.
- **Linux testato**: i file Linux non sono più in beta: testati su Fedora.
- **Guida Linux**: la guida del giocatore ha una parte Linux: quale file scaricare, come avviarlo e il compilatore da installare.
- **Risoluzione 3D automatica**: una nuova scelta «Auto» alza o abbassa la risoluzione del 3D in base a quello che il tuo PC regge senza rallentare. ×2 resta l'impostazione predefinita.

### Modifiche
- **Inazuma Eleven non è più un'anteprima**: tutta la sua storia è stata giocata fino ai titoli di coda.
- **Versioni europee e italiana testate**: Inazuma Eleven 2 Firestorm e Blizzard (Europa) e Inazuma Eleven (Europa, Italia) sono stati verificati: caricamento di un salvataggio, passeggiata, menu, salvataggio.
- **Un gioco più leggero**: con le lettere del gioco (l'impostazione di base), il gioco chiede un po' meno al processore.
- **Un nome più chiaro per la mod del testo HD**: «HD text (choose a font)» («Texte HD (police au choix)» sulle cartucce francesi). Di base non cambia nulla; scegli un font nelle sue opzioni per ridisegnare il testo.
- **Ogni versione ha le sue mod integrate**: anche Inazuma Eleven 2 europeo riceve la sua mod del testo HD.
- **Schede dei salvataggi rapidi** del menu di pausa con gli angoli leggermente arrotondati.

### Correzioni
- **Rallentamenti ad alta risoluzione 3D**: quando il PC non riesce a stare al passo (3D ×4 e oltre), alcuni fotogrammi non vengono mostrati perché il gioco e il suono mantengano la loro velocità.
- **Piccoli salti nel suono**: dopo una minima mancanza venivano aggiunti fino a 55 ms di silenzio; ora si riempie solo la mancanza reale.
- **Schermo panoramico**: lo stilo funziona nelle bande laterali (cartucce francesi ed europee); la borsa posata a destra torna visibile quando lo schermo panoramico è disattivato; un tocco fuori dall'immagine non tocca più nulla.
- **Arresto anomalo caricando un salvataggio rapido con il 3D ×2 o più**.
- **Il gioco poteva bloccarsi dopo un arresto anomalo** invece di chiudersi con il suo rapporto.
- **Dati del gioco illeggibili**: ora il gioco lo dice invece di chiudersi in silenzio.
- **File delle impostazioni salvato con il Blocco note**: un segno invisibile all'inizio del file faceva saltare la sua prima riga.
- **Linux: finestra grigia** pochi secondi dopo l'avvio del launcher (Fedora, Arch, SteamOS).
- **La tua scelta del font HD è conservata** nonostante il nuovo nome della mod.
- **Menu di pausa con il controller**: la croce ora scorre le impostazioni, sinistra e destra le cambiano, e i tasti di conferma e indietro funzionano.
- **3D che passava da nitido a sgranato** a 3D ×2 e oltre quando il PC era carico.
- **Fotogrammi intermedi** (3D più fluido): si mettono in pausa da soli quando il PC non regge, invece di rallentare il gioco.
- **Sottili linee scure sul terreno** lungo i bordi del suolo 3D ad alta risoluzione (campo del fiume e altrove).
- **Schermo panoramico: camminare con lo stilo** non fa più tornare indietro quando lo stilo esce dall'immagine 4:3.
- **Contorni sottili inclinati** tratteggiati nel menu di pausa e nel launcher su alcuni schermi (soprattutto su Linux).
- **Linux: errori della tastiera nel log del gioco**: il gioco ora parte con le librerie del tuo sistema, non quelle del launcher.
- **Riavviare dal menu di pausa**: la musica del launcher non riparte più mentre giochi, e il log del gioco continua dopo il riavvio.
- **Menu di pausa con il controller**: destra dall'elenco delle pagine torna sempre nella pagina, e l'evidenziazione gialla è disegnata senza interruzioni.
- **Linux: la scheda selezionata** ha di nuovo il suo contorno chiaro tutto intorno.
- **I messaggi in basso nel launcher** («… è pronto») scompaiono di nuovo dopo qualche secondo invece di restare sopra la barra delle scorciatoie.

## 0.1.31

### Novità
- **Scorrimento fluido**: la nuova impostazione Sincronia verticale (Impostazioni › Schermo, Auto di base) evita che l'immagine scatti o si strappi scorrendo a schermo intero.
- **Lo schermo panoramico in un'unica impostazione**: Impostazioni › Schermo ha ora una sola scelta Schermo panoramico, Auto, 16:9, 21:9 o No, che allarga insieme la finestra e il 3D, come nel menu di pausa; Auto sceglie in base alla forma del tuo schermo.
- **Touch screen con il controller**: Impostazioni › Comandi regola il cursore dello stilo del controller: la levetta che lo muove, la velocità, l'accelerazione e i tasti che toccano.
- **Tutte le regioni della tua cartuccia**: Inazuma Eleven 2 Firestorm e Blizzard europei, e Inazuma Eleven europeo e italiano sono ora riconosciuti e conservati, ciascuno come una versione a sé accanto a quelle francesi. Diventano giocabili appena il kit di gioco costruisce la loro regione; il menu dei giochi indica quando uno è in attesa. Inazuma Eleven giapponese è riconosciuto, ma non ancora supportato.
- **Badge della regione**: un piccolo badge FR, EU, IT o JP accanto al nome del gioco indica la cartuccia con cui giochi, nella home, nei salvataggi, nella galleria, nelle mod, nella musica e nella ricerca.
- **Italiano e giapponese**: il launcher parla ora anche italiano e giapponese, e si avvia nella lingua del tuo sistema quando è inglese, francese, italiano o giapponese.
- **Cosa cambia tra Fire Storm e Blizzard**: la (i) accanto al nome del gioco ora elenca i giocatori, le tecniche speciali, gli avversari e le divise di ogni versione, e tiene le differenze della storia dietro un pulsante «Mostra gli spoiler».
- **Segnala un bug dal launcher**: «Segnala un bug» (in basso a destra, o Impostazioni › Avanzate) invia un titolo, una descrizione, fino a 3 screenshot e l'ultimo registro del gioco al forum dei bug del server Discord, con gioco, versioni e sistema già compilati. Se non si può inviare, salvala in .zip per pubblicarla tu.
- **Modalità diagnostica e registri del gioco** (Impostazioni › Avanzate): ogni partita tiene il suo registro (gli ultimi 10 per gioco), da leggere, copiare, salvare o allegare a una segnalazione; con la modalità diagnostica il gioco scrive registri dettagliati che aiutano a trovare un bug.

### Modifiche
- **Nuove impostazioni predefinite**: una nuova installazione parte in inglese, a schermo intero e con lo schermo panoramico su Auto, e le copie di sicurezza tengono fino a 250 MB, salvataggi rapidi compresi. Le copie di sicurezza ancora ai vecchi 100 MB passano una volta a 250 MB; le altre impostazioni che hai già scelto restano.
- **Riavvolgimento con il controller**: tenere premuto L2 riavvolge, tenere premuto R2 accelera ancora (Impostazioni › Comandi).
- **Discord sempre attivo**: il tuo profilo Discord mostra che stai giocando quando l’app Discord è aperta; l’interruttore in Impostazioni › Informazioni non c’è più.
- **Una voce per gioco**: il menu dei giochi torna a una voce per gioco, Inazuma Eleven e Inazuma Eleven 2 (Fire Storm | Blizzard), con la regione e la lingua della cartuccia che hai dato. «Aggiungi una cartuccia» elenca le regioni compatibili, riconosce il file e lo mette da solo sotto la versione giusta; un gioco che hai in due regioni ha un piccolo selettore FR / EU·EN.
- **La risoluzione 3D per dimensione**: le scelte indicano ora la dimensione di ogni schermo, da DS originale (256 × 192) a 2560 × 1920, con il multiplo in piccolo, invece di nomi come 720p che per i video significano altro.
- **Editor solo sulle cartucce verificate**: l’editor dei salvataggi e l’editor modificano le cartucce francesi; per le altre regioni mostrano i dati in sola lettura finché il loro formato non è verificato.

### Correzioni
- **Aggiungere una cartuccia dal menu dei giochi**: scelto il file, la preparazione del gioco ora appare nella home con il suo avanzamento, come per la tua prima cartuccia, invece di procedere senza mostrare nulla dietro un errore; Annulla funziona in ogni fase e non lascia copie a metà; il launcher non chiede più di chiudere un gioco già chiuso; e il menu dei giochi ha un solo «Aggiungi una cartuccia».
- **Una finestra più grande e un benvenuto più chiaro**: il launcher si apre più grande (circa tre quarti dello schermo), la barra delle scorciatoie in basso non lascia più trasparire il testo, la pagina di benvenuto sta tutta senza scorrere (l’elenco delle cartucce accettate si apre su richiesta) e, prima della tua prima cartuccia, il menu dei giochi mostra «Nessun gioco» invece di nominare un gioco.
- **Salvataggi rapidi con mod**: l'elenco dei salvataggi rapidi ora indica le mod di ogni gruppo di slot, e le stesse mod ritrovano i loro salvataggi rapidi dopo un nuovo salvataggio nell'editor o una mod rimessa con un altro nome.

## 0.1.30

### Novità
- **Inazuma Eleven 1**: la tua cartuccia francese di Inazuma Eleven è ora riconosciuta e preparata come IE2. Sceglila nel menu dei giochi in alto; ha i suoi salvataggi, impostazioni, mod, immagini e il suo editor. Richiede il kit di gioco 0.1.60, che il launcher scarica da solo.
- **Navigazione con tastiera e controller**: le frecce o la croce direzionale passano da un pulsante all’altro, Invio (A) preme, Esc (B) chiude, Q / E (LB / RB) cambiano scheda, come indicano gli aiuti in fondo allo schermo.
- **Galleria: vista grande ed eliminazione**: un doppio clic (o Invio, A) mostra uno screenshot in grande, e Canc (Y) lo mette da parte dopo una conferma.
- **Editor: più dettagli sulle partite**: il livello dell’avversario, il campo, la regola, la musica, il tempo in cui inizia la partita, la schermata VS, e se l’avversario tiene i giocatori che hai reclutato.
- **Editor: prezzi di reclutamento**: la pagina di un giocatore mostra e cambia il livello a cui arriva e il suo costo in punti amicizia.

### Modifiche
- **Ogni impostazione del gioco in un solo posto**: schermo, audio, avanti veloce, riavvolgimento e notifiche degli obiettivi si impostano ora solo nel menu di pausa del gioco, che li applica subito. Il launcher tiene la lingua, le icone dei pulsanti, le copie di sicurezza, gli aggiornamenti, le cartelle e Discord.
- **Salvataggi e mod per gioco**: i salvataggi e le mod di IE1 compaiono solo sotto IE1, quelli di IE2 solo sotto IE2.

### Correzioni
- **Salvataggi di altre regioni**: un salvataggio fatto con una cartuccia spagnola, europea o di un’altra regione è ora elencato sotto entrambe le versioni di IE2, con una piccola etichetta che ne indica la cartuccia.
- **Controller Xbox via Bluetooth**: ora mostra i pulsanti Xbox invece di quelli PlayStation.
- **Pulsanti che non facevano nulla**: sono stati tolti, e il pulsante del salvataggio sopra gli obiettivi apre la lista dei salvataggi.
