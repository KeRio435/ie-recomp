# Preguntas frecuentes

<sub><a href="faq.md">English</a> · <a href="faq.fr.md">Français</a> · <a href="faq.it.md">Italiano</a> · <a href="faq.ja.md">日本語</a> · <b>Español</b> · <a href="faq.de.md">Deutsch</a></sub>

> Traducción nueva: las correcciones de hablantes nativos de español son bienvenidas.

### ¿Es un emulador?
No. El código del juego se traduce una sola vez a código nativo para tu ordenador (recompilación estática) y después se compila en tu equipo. Solo las partes de la DS con las que habla el juego (pantallas, sonido, pantalla táctil, partidas guardadas) se reconstruyen en el motor.

### ¿Es gratis? ¿Necesito una cuenta?
Es gratis y no hace falta ninguna cuenta. No se envía nada a ningún sitio, salvo lo que Discord muestra en tu perfil cuando su aplicación está abierta.

### ¿Dónde consigo el juego?
De tu propio cartucho: IE Recomp no incluye ningún dato del juego ni descarga nunca el juego. Necesitas el archivo `.nds` (o `.3ds` / `.cci` descifrado para *Inazuma Eleven 3* en la próxima versión) de un cartucho compatible (consulta la siguiente pregunta), obtenido a partir de un cartucho que poseas.

### ¿Qué versiones funcionan?
Jugables de principio a fin: *Inazuma Eleven 2* en francés (*Tempête de Feu* `BEEF`, *Tempête de Glace* `BEBF`) e *Inazuma Eleven* en francés (`YEEF`), historia y después del final. Jugables y probadas (el mismo programa, comprobado con una partida guardada: cargar, caminar, menús y guardar): *Inazuma Eleven 2: Firestorm* y *Blizzard* europeos (`BEEP`, `BEBP`) e *Inazuma Eleven* europeo e italiano (`YEEP`, `YEEI`). Las ediciones españolas (`YEES`, `BEES`, `BEBS`), italianas de IE2 (`BEEI`, `BEBI`), el *Inazuma Eleven* japonés (`YEEJ`) y *Inazuma Eleven 3* (3DS Europa) ya se están preparando para el próximo lanzamiento. El lanzador comprueba el archivo y te indica de qué juego y región se trata. El progreso de cada versión está en [Estado](lang/README.es.md#estado).

### ¿En qué idiomas está el lanzador?
Inglés, francés, italiano, japonés, español y alemán: en el primer inicio se abre en inglés, y en Ajustes › Idioma puedes cambiarlo. Las traducciones nuevas agradecen las correcciones de hablantes nativos.

### ¿Puedo conservar mi partida de la DS o de un emulador?
Sí: importa tu `.sav` en la pestaña Partidas (o desde la pantalla de inicio). El lanzador hace una copia de seguridad de tus partidas antes de cada sesión.

### Mis guardados rápidos dejaron de funcionar tras una actualización.
Los guardados rápidos solo funcionan con la versión del juego que los creó. Tu partida guardada del juego nunca se ve afectada: cárgala y vuelve a guardar dentro del juego. Usa los guardados rápidos por comodidad, no como única partida guardada.

### Windows muestra «Windows protegió tu PC».
El instalador todavía no está firmado. Haz clic en «Más información» y luego en «Ejecutar de todas formas».

### El juego va lento.
Baja primero la resolución 3D (menú de pausa del juego › Pantalla): ×2 es el valor predeterminado; ×4 o más necesita un procesador de varios núcleos.

### ¿Funciona en Linux o macOS?
Sí, ambos están probados. Linux: AppImage o tar.xz en la página de versiones, con el compilador de C++ del sistema (probado en Fedora): consulta [En Linux](player-guide.es.md#en-linux). macOS: el `.dmg` en la página de versiones (macOS 11 o posterior), probado en Apple Silicon; también debería funcionar en Mac Intel: consulta [En Mac](player-guide.es.md#en-mac). Android: todavía no hay versión pública.

### ¿Habrá versión para iOS (iPhone / iPad)?
No en la App Store: las normas de Apple impiden la recompilación estática sin distribuir código del juego (algo que IE Recomp nunca hace). Solo se planteará una versión para iOS mediante instalación externa (*sideloading*), después de Android y de *Inazuma Eleven 3* (3DS).

### ¿Cómo informo de un error?
[Abre un informe en GitHub](https://github.com/NassCT/ie-recomp/issues/new) o pregunta en [Discord](https://discord.gg/wWQhqh8KJU). Consulta [Contribuir](../CONTRIBUTING.md#report-a-bug) (en inglés) para ver qué datos conviene incluir.
