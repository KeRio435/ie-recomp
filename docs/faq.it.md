# FAQ

<sub><a href="faq.md">English</a> · <a href="faq.fr.md">Français</a> · <b>Italiano</b> · <a href="faq.ja.md">日本語</a> · <a href="faq.es.md">Español</a> · <a href="faq.de.md">Deutsch</a></sub>

> Traduzione nuova: le correzioni di chi parla italiano sono benvenute.

### È un emulatore?
No. Il codice del gioco è tradotto una volta in codice per il tuo PC (ricompilazione statica), poi costruito sul tuo computer. Solo le parti del DS con cui il gioco comunica (schermi, audio, touch screen, salvataggi) sono ricostruite nel motore.

### È gratis? Serve un account?
Gratis, senza account. Non viene inviato nulla da nessuna parte, a parte ciò che Discord mostra sul tuo profilo quando la sua app è aperta.

### Dove trovo il gioco?
Nella tua cartuccia: IE Recomp non fornisce alcun dato del gioco e non scarica mai il gioco. Ti serve il file `.nds` (oppure, in arrivo nella prossima versione, un dump `.3ds` / `.cci` decifrato per *Inazuma Eleven 3* europeo) creato da una cartuccia che possiedi (vedi la domanda successiva).

### Quali versioni funzionano?
Giocabili dall’inizio alla fine: *Inazuma Eleven 2* francese (*Tempête de Feu* `BEEF`, *Tempête de Glace* `BEBF`) e *Inazuma Eleven* francese (`YEEF`), storia e post-gioco. Giocabili e testate (lo stesso programma, verificato con un salvataggio: caricamento, giro sulla mappa, menu, salvataggio): *Inazuma Eleven 2: Firestorm* e *Blizzard* europee in inglese (`BEEP`, `BEBP`) e *Inazuma Eleven* europea inglese e italiana (`YEEP`, `YEEI`). In arrivo nella prossima versione (19 cartucce in totale): *Inazuma Eleven* spagnolo (`YEES`), *Inazuma Eleven* giapponese (`YEEJ`, 2008 — **Anteprima**), *Inazuma Eleven 2* italiano (*Tempesta di Fuoco* `BEEI`, *Bufera di Neve* `BEBI`), *Inazuma Eleven 2* spagnolo (*Tormenta de Fuego* `BEES`, *Ventisca Eterna* `BEBS`) e tutte e 6 le edizioni europee Nintendo 3DS di *Inazuma Eleven 3* (*Ogre all'attacco!* `AXGP`/`AXGZ`, *Fuoco Esplosivo* `AXBP`/`AXBZ`, *Lampo Folgorante* `AXSP`/`AXSZ` — **Anteprima**). L’editor dei salvataggi (punti, oggetti, livelli dei giocatori e le 6 tecniche speciali apprese di ciascun giocatore) e l’editor del gioco supportano tutte e 4 le cartucce europee di *Inazuma Eleven* e tutte e 8 quelle di *Inazuma Eleven 2* (in arrivo nella prossima versione per IE1 e IE2 EN/IT/ES), mentre la versione giapponese `YEEJ` resta in sola lettura. Il launcher controlla il file e ti dice di quale gioco e regione si tratta. Lo stato di ogni versione: [Stato del progetto](lang/README.it.md#stato-del-progetto).

### In quali lingue è il launcher?
Inglese, francese, italiano, giapponese, spagnolo e tedesco nel launcher, nel menu pausa del gioco, nelle guide e sul sito web: al primo avvio si apre in inglese, e Impostazioni › Launcher la cambia. Le correzioni di chi parla queste lingue sono sempre benvenute.

### Posso tenere il salvataggio del DS o di un emulatore?
Sì: importa il tuo `.sav` (o `.dsv` di DeSmuME) nella scheda Salvataggi (o nella home). Il launcher verifica che il file corrisponda al gioco scelto (e normalizza i salvataggi da 512 KiB / `.dsv` a 64 KiB) e fa una copia di backup dei salvataggi prima di ogni partita.

### I miei salvataggi rapidi non funzionano più dopo un aggiornamento.
I salvataggi rapidi funzionano solo con la versione del gioco che li ha creati. Il salvataggio del gioco non è mai toccato: caricalo e salva di nuovo nel gioco. Usa i salvataggi rapidi come comodità, non come unico salvataggio.

### Windows dice «PC protetto da Windows».
Il programma di installazione non è ancora firmato. Fai clic su «Ulteriori informazioni», poi «Esegui comunque».

### Il gioco è lento.
Abbassa prima la risoluzione 3D (o impostala su Auto nel menu pausa del gioco › Schermo): ×2 è il valore predefinito; da ×4 in su serve un processore con più core (il prossimo kit di gioco aggiunge il rendering 3D multi-core e il limite a 30 fps).

### Funziona su Linux o macOS?
Sì, entrambi testati. Linux: AppImage o tar.xz nella pagina delle versioni, con il compilatore C++ del sistema (testato su Fedora): vedi [Su Linux](player-guide.it.md#su-linux). macOS: il .dmg nella pagina delle versioni (macOS 11 o successivo), testato su Apple silicon (con shader GPU Metal nativi per FXAA, SMAA e AMD FSR 1 in arrivo nella prossima versione); anche i Mac Intel dovrebbero funzionare: vedi [Su Mac](player-guide.it.md#su-mac). Android: nessuna versione pubblica per ora.

### Ci sarà una versione per iOS (iPhone / iPad)?
Non sull’App Store: le regole di Apple impediscono la ricompilazione statica senza distribuire il codice del gioco (cosa che IE Recomp non fa mai). Una versione iOS sarà presa in considerazione solo tramite sideloading, dopo Android e *Inazuma Eleven 3* (3DS).

### Come segnalo un bug?
[Apri un ticket](https://github.com/NassCT/ie-recomp/issues/new) o chiedi su [Discord](https://discord.gg/wWQhqh8KJU). Vedi [Contribuire](../CONTRIBUTING.md#report-a-bug) (in inglese) per cosa includere.
