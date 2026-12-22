# Notas de versión para jugadores

Traducción de en.md: mismas versiones, mismas entradas y mismos títulos de sección (traducidos). Las versiones anteriores a la 0.1.30 solo están en inglés. Traducción nueva: las correcciones de hablantes nativos de español son bienvenidas.

## 0.1.33

### Añadido
- **Cinco cartuchos nuevos**: Inazuma Eleven (España), Inazuma Eleven 2 Tempesta di Fuoco y Bufera di Neve (Italia), e Inazuma Eleven 2 Tormenta de Fuego y Ventisca Eterna (España) ya se pueden jugar, cada uno con su mod de texto HD.
- **Inazuma Eleven (Japón) en vista previa**: ya se puede jugar el cartucho japonés. Sigue marcado como «Vista previa» hasta que se pruebe más; sus partidas guardadas aparecen en la lista, pero todavía no se pueden editar.
- **Inazuma Eleven 3 (3DS) en camino**: tu cartucho se reconoce y aparece como vista previa; el juego llegará pronto en su propia versión.
- **Español y alemán**: el lanzador y el menú de pausa ya están también en español y en alemán, seis idiomas en total.
- **Pantalla inferior en una segunda ventana**: el ajuste «Segunda ventana» abre la pantalla inferior en su propia ventana, para colocarla en otro monitor. F4 intercambia las dos pantallas.
- **Límite de 30 fps**: el juego muestra un fotograma de cada dos mientras el juego, el sonido y los controles mantienen toda su velocidad. Útil con herramientas de generación de fotogramas como Lossless Scaling.
- **Pantalla panorámica 16:10**: una nueva opción junto a 16:9 y 21:9. Automático la elige en pantallas con esa forma, como la Steam Deck.
- **Prueba de rendimiento**: un botón en la página Pantalla del menú de pausa mide las resoluciones 3D de ×1 a ×4 durante un minuto aproximadamente y recomienda la más alta que tu ordenador mantiene fluida.
- **Esquema de los controles**: la página Controles del menú de pausa muestra una DS. Haz clic en uno de sus botones y pulsa la tecla o el botón que quieras asignarle.
- **Logros en RecompLauncher**: el juego ahora envía sus logros a RecompLauncher.
- **Discord para Inazuma Eleven**: en todos los cartuchos de Inazuma Eleven, Discord muestra dónde estás, tu partido y su marcador en directo, como en Inazuma Eleven 2.
- **Editor de partidas guardadas para Inazuma Eleven**: las partidas guardadas europeas de Inazuma Eleven ya se pueden editar también: puntos, objetos, niveles y ajustes.
- **Técnicas en el editor de partidas guardadas**: cambia las seis técnicas aprendidas por cada jugador, en Inazuma Eleven e Inazuma Eleven 2.
- **El editor del juego en más cartuchos**: los cartuchos en inglés, italiano y español de Inazuma Eleven e Inazuma Eleven 2 ya tienen el editor del juego.
- **Partidas editadas e importadas marcadas**: una partida cambiada en el editor muestra «Modificada» y una importada, «Importada». La marca se queda para siempre, incluso tras restaurar una copia de seguridad.
- **Mac en RecompLauncher y Quiver**: estos catálogos ya pueden instalar el juego en un Mac.
- **Imagen más nítida en Mac**: FXAA, SMAA y AMD FSR 1 ya funcionan también en Mac.
- **Pantallas pequeñas**: el lanzador se adapta a pantallas de hasta 1024 × 640, PC portátiles de juego incluidos.
- **Informar de un error**: la ventana indica ahora que los informes son públicos en el canal #bugs de Discord y que tu nombre de usuario se oculta en los registros enviados.

### Cambiado
- **Ajustes más sencillos**: ocho páginas en lugar de trece, nada se pide dos veces y los ajustes de imagen poco usados quedan plegados. Las copias de seguridad incluyen ahora siempre los guardados rápidos, dentro del espacio que elijas. El texto y los botones crecen con la ventana.
- **Títulos de los cartuchos**: cada juego muestra en grande el título original de su cartucho y, debajo y en pequeño, el nombre de esa edición en tu idioma cuando es distinto. La etiqueta región · idioma siempre es exacta, Ctrl K encuentra los dos nombres y cambiar de región nunca pasa de Firestorm a Blizzard.
- **Una pantalla panorámica más amplia**: los personajes en 3D de los lados de la imagen ya no desaparecen demasiado pronto, y los cartuchos europeos de Inazuma Eleven tienen la pantalla táctil ampliada y la bolsa en las bandas laterales.
- **3D más rápido a alta resolución**: desde 3D ×2, el 3D se dibuja en hasta cuatro núcleos del procesador; unas 2,6 veces más rápido en ×4.
- **Un lanzador más ligero**: solo lee las partes del cartucho que necesita y recuerda lo que ha encontrado, y las tareas largas ya no congelan su ventana.
- **Primer inicio en inglés**: el lanzador se abre en inglés hasta que eliges tu idioma en Ajustes.
- **Fondos sacados de tu cartucho**: el lanzador ya no trae fondos propios; usa una imagen de tu cartucho o una imagen tuya.
- **Más cómodo con teclado y mando**: la galería se amplía y se recorre con las flechas, los mods se reordenan con el teclado y muestran mejor sus conflictos, y la página de logros muestra tus puntos.
- **Importación de partidas comprobada**: se rechaza una partida vacía, dañada o de otro juego. Se aceptan las partidas de DeSmuME (.dsv) y de tarjetas flash.
- **Partidas de cada versión**: primero aparecen las partidas del cartucho en uso. Las creadas con otro cartucho (otra región, o Tormenta de Fuego en Ventisca Eterna) se agrupan en «Otras versiones» y solo se inician tras un aviso, con un botón «Jugar de todos modos». Al importar una partida de otro juego se indica su versión exacta. Importar una de esas partidas también pregunta antes, con « Importar de todos modos ». Ambas preguntas tienen la casilla « No volver a mostrar este mensaje »; Ajustes › Avanzado vuelve a activar la pregunta.
- **Ajustes para todos los juegos, o para un juego**: tus preferencias (controles, iconos de los botones, idioma, volumen, pantalla completa, sincronización vertical, pantalla panorámica, filtro de pantalla, tamaño de la ventana) ahora son las mismas en todos los juegos. Lo que depende de tu PC o del juego (resolución 3D, antialiasing, FSR, suavizado de texturas, fotogramas intermedios, motor de renderizado, límite de fotogramas, disposición de las pantallas) se guarda por juego, igual en todas sus versiones, para que un juego más exigente pueda tener un 3D más bajo. Cada ajuste lo indica: « Todos los juegos » o el nombre del juego.

### Corregido
- **Editor del juego y técnicas**: la nota « cambia el juego para todas las partidas » ahora está arriba de la página, y las técnicas de un jugador ahí son las que aprende al subir de nivel. Para cambiar las que ya conoce en tu partida, un botón abre el editor de partidas en ese jugador.
- **Etiquetas de región** como « Tormenta de Fuego · ES »: ya no se cortan en la lista de partidas ni en el menú de partidas.
- **Elegir el cartucho**: cambiar rápido de un cartucho a otro, por ejemplo Tempête de Feu → Tempête de Glace → Tempête de Feu, a veces acababa en el equivocado. El cartucho que eliges es ahora siempre el que se muestra y se juega.
- **Chasquidos en el sonido** cuando el juego recuperaba el retraso tras un momento exigente, y un retraso del sonido más largo al arrancar.
- **Una línea fina junto a los cuadros de diálogo** en pantalla panorámica.
- **Menú de pausa con mando**: B vuelve a la lista de páginas en lugar de cerrar el menú; púlsalo otra vez para seguir jugando.
- **Falso «archivo que falta»** en la página «Troubleshoot» de RecompLauncher.
- **Nombres con acentos en las partidas guardadas**: los nombres con letras como ñ, é o ü de las partidas europeas se muestran correctamente.
- **Importar partidas de emulador**: la ventana de importación también muestra las partidas .dsv (DeSmuME); antes solo se podían elegir archivos .sav.
- **Carpetas con acentos** (Windows): el juego funciona cuando el nombre de su carpeta tiene letras acentuadas o japonesas.
- **Pantallas de 120 a 240 Hz**: la imagen sigue fluida, sin cortes de imagen.
- **Registros exportados**: tu nombre de usuario ahora se oculta también en las rutas de los registros del juego exportados.
- **Un registro del juego que podía llenar el disco** cuando algo iba mal en el juego.
- **Archivos de ajustes** escritos de forma segura: cerrar el juego mientras guarda ya no deja un archivo dañado.
- **Ventanas superpuestas**: Esc y B solo cierran la ventana de arriba, y los atajos ya no actúan en la página de detrás.
- **Editor del juego**: las listas largas muestran todas las filas, no solo las 300 primeras.
- **Muchas correcciones de estabilidad** en el juego y en el lanzador: memoria, sonido, tareas en segundo plano e imagen.

## 0.1.32

### Añadido
- **Nombres de técnicas en HD**: con una fuente HD elegida en el mod de texto HD, el nombre que aparece sobre la animación 3D de una técnica durante un partido se dibuja nítido a la resolución 3D, igual que el resto del texto.
- **Ajustes del juego en RecompLauncher y Quiver**: la página del juego en estos catálogos muestra ahora sus ajustes más útiles.
- **macOS**: un lanzador para Mac (macOS 11 o posterior), probado en Apple Silicon; también debería funcionar en Mac Intel. La guía del jugador explica el primer inicio.
- **Linux probado**: los archivos de Linux ya no están en beta: probados en Fedora.
- **Guía de Linux**: la guía del jugador incluye ahora una sección de Linux: qué archivo descargar, cómo iniciarlo y el compilador que hay que instalar.
- **Resolución 3D automática**: una nueva opción «Auto» sube o baja la resolución 3D a lo que tu ordenador pueda mantener fluido. ×2 sigue siendo el valor predeterminado.

### Cambiado
- **Inazuma Eleven ya no es un avance**: se ha jugado toda su historia hasta los créditos finales.
- **Versiones europeas e italiana probadas**: Inazuma Eleven 2 Firestorm y Blizzard (Europa) e Inazuma Eleven (Europa, Italia) se han comprobado: cargar una partida, caminar, menús y guardar.
- **Un juego más ligero**: con las letras originales del juego (el valor predeterminado), el juego exige algo menos al procesador.
- **Un nombre más claro para el mod de texto HD**: «HD text (choose a font)» («Texte HD (police au choix)» en los cartuchos franceses). Por defecto no cambia nada; elige una fuente en sus opciones para redibujar el texto.
- **Cada versión recibe sus mods integrados**: Inazuma Eleven 2 europeo recibe también su mod de texto HD.
- **Tarjetas de guardado rápido** en el menú de pausa con las esquinas ligeramente redondeadas.

### Corregido
- **Ralentizaciones a alta resolución 3D**: cuando el ordenador no da abasto (3D ×4 o más), se omiten algunos fotogramas en pantalla para que el juego y el sonido mantengan su velocidad.
- **Pequeños saltos en el sonido**: tras un corte diminuto se añadían hasta 55 ms de silencio; ahora solo se rellena el vacío real.
- **Pantalla panorámica**: el lápiz táctil funciona en las bandas laterales (cartuchos franceses y europeos); la bolsa colocada a la derecha vuelve a verse al desactivar la pantalla panorámica; los toques fuera de la imagen ya no pulsan nada.
- **Cierre inesperado al cargar un guardado rápido en 3D ×2 o superior**.
- **El juego podía quedarse colgado tras un fallo** en lugar de cerrarse con su informe.
- **Datos del juego ilegibles**: ahora el juego avisa en lugar de cerrarse en silencio.
- **Archivo de ajustes guardado con el Bloc de notas**: una marca invisible al principio del archivo hacía que el juego saltara su primera línea.
- **Linux: ventana gris** pocos segundos después de abrir el lanzador (Fedora, Arch, SteamOS).
- **Tu elección de fuente HD se conserva** tras el nuevo nombre del mod.
- **Menú de pausa con mando**: la cruceta ahora recorre los ajustes, izquierda y derecha los cambian, y los botones de confirmar y atrás funcionan.
- **3D que alternaba entre nítido y pixelado** en 3D ×2 o más cuando el ordenador estaba ocupado.
- **Fotogramas intermedios** (3D más fluido): se pausan solos cuando el ordenador no puede mantener el ritmo, en lugar de ralentizar el juego.
- **Líneas oscuras finas en el suelo** a lo largo de los bordes del suelo 3D a alta resolución (campo del río y otros lugares).
- **Pantalla panorámica: caminar con el lápiz táctil** ya no da la vuelta cuando el lápiz sale de la imagen 4:3.
- **Contornos finos inclinados** que se veían discontinuos en el menú de pausa y en el lanzador en algunas pantallas (sobre todo en Linux).
- **Linux: errores de teclado en el registro del juego**: el juego ahora arranca con las bibliotecas de tu sistema, no con las del lanzador.
- **Reiniciar desde el menú de pausa**: la música del lanzador ya no vuelve a sonar mientras juegas, y el registro del juego continúa tras el reinicio.
- **Menú de pausa con mando**: pulsar derecha desde la lista de páginas vuelve siempre a la página, y el resaltado amarillo se dibuja sin cortes.
- **Linux: la pestaña seleccionada** vuelve a mostrar su contorno claro por completo.
- **Los mensajes en la parte inferior del lanzador** («… está listo») vuelven a desaparecer tras unos segundos en lugar de quedarse sobre la barra de atajos.

## 0.1.31

### Añadido
- **Desplazamiento fluido**: el nuevo ajuste Sincronización vertical (Ajustes › Pantalla, Auto por defecto) evita tirones y cortes de imagen al desplazarse a pantalla completa.
- **Pantalla panorámica en un solo ajuste**: Ajustes › Pantalla tiene ahora una sola opción Pantalla panorámica —Auto, 16:9, 21:9 o Desactivado— que amplía a la vez la ventana y el 3D, igual que en el menú de pausa; Auto elige según la forma de tu pantalla.
- **Pantalla táctil con mando**: Ajustes › Controles configura el cursor del lápiz táctil con mando: el stick que lo mueve, su velocidad, su aceleración y los botones que tocan.
- **Todas las regiones de tu cartucho**: Inazuma Eleven 2 Firestorm y Blizzard europeos e Inazuma Eleven europeo e italiano se reconocen y conservan ahora como versiones independientes junto a las francesas. Se vuelven jugables en cuanto el kit del juego compila su región; el menú de juegos avisa cuando una está a la espera. Inazuma Eleven japonés se reconoce, pero aún no es compatible.
- **Etiquetas de región**: una pequeña etiqueta FR, EU, IT o JP junto al nombre del juego indica qué cartucho estás jugando en Inicio, Partidas, Galería, Mods, Música y Buscar.
- **Italiano y japonés**: el lanzador habla ahora también italiano y japonés, y arranca en el idioma de tu sistema cuando es inglés, francés, italiano o japonés.
- **Diferencias entre Tormenta de Fuego y Ventisca Eterna**: la (i) junto al nombre del juego detalla ahora los jugadores, supertécnicas, rivales y equipaciones exclusivos de cada versión, y guarda las diferencias de la historia tras un botón «Mostrar spoilers».
- **Informar de un error desde el lanzador**: «Informar de un error» (abajo a la derecha o en Ajustes › Avanzado) envía un título, una descripción, hasta 3 capturas de pantalla y el último registro del juego al foro de errores del servidor de Discord, con juego, versiones y sistema rellenados. Si no se puede enviar, guárdalo en .zip para publicarlo tú mismo.
- **Modo diagnóstico y registros del juego** (Ajustes › Avanzado): cada partida guarda su registro (los 10 últimos por juego) para leerlo, copiarlo, guardarlo o adjuntarlo a un informe; con Modo diagnóstico activado, el juego escribe registros detallados que ayudan a encontrar errores.

### Cambiado
- **Nuevos valores predeterminados**: una instalación nueva empieza en inglés, a pantalla completa y con pantalla panorámica en Auto, y las copias de seguridad guardan hasta 250 MB, guardados rápidos incluidos. Las copias que seguían en el límite antiguo de 100 MB pasan una vez a 250 MB; los demás ajustes que ya elegiste se conservan.
- **Rebobinado con mando**: mantener pulsado L2 rebobina y mantener pulsado R2 sigue activando el avance rápido (Ajustes › Controles).
- **Discord siempre activo**: tu perfil de Discord muestra a qué estás jugando siempre que la aplicación de Discord esté abierta; se ha quitado el interruptor de Ajustes › Acerca de.
- **Una sola entrada por juego**: el menú de juegos vuelve a tener una entrada por juego, Inazuma Eleven e Inazuma Eleven 2 (Tormenta de Fuego | Ventisca Eterna), con la región y el idioma del cartucho elegido. «Añadir un cartucho» lista las regiones compatibles, reconoce el archivo y lo clasifica solo en la versión correcta; un juego con dos regiones muestra un pequeño selector FR / EU·EN.
- **Resolución 3D por tamaño**: las opciones indican ahora el tamaño al que se dibuja cada pantalla, desde DS original (256 × 192) hasta 2560 × 1920 con el múltiplo en pequeño, en lugar de nombres como 720p que significaban otra cosa en vídeo.
- **Editores solo en cartuchos verificados**: el editor de partidas y el editor modifican los cartuchos franceses; en las demás regiones muestran los datos en solo lectura hasta comprobar su formato.

### Corregido
- **Añadir un cartucho desde el menú de juegos**: al elegir el archivo, la preparación del juego se muestra ahora en la página de inicio con su progreso, igual que con el primer cartucho, en lugar de ejecutarse oculta tras un error; Cancelar funciona en cada paso y no deja archivos a medias; el lanzador ya no pide cerrar un juego que ya está cerrado; y el menú de juegos tiene un único botón «Añadir un cartucho».
- **Ventana más grande y bienvenida más clara**: el lanzador se abre más grande (unas tres cuartas partes de la pantalla), la barra inferior de atajos ya no deja transparentar texto, la página de bienvenida cabe sin desplazarse (la lista de cartuchos admitidos se despliega a petición) y, antes del primer cartucho, el menú de juegos muestra «Ningún juego todavía» en lugar de nombrar uno.
- **Guardados rápidos con mods**: la lista de guardados rápidos indica ahora los mods asociados a cada grupo de ranuras, y los mismos mods vuelven a encontrar sus guardados rápidos tras volver a guardar el mod del editor o reinstalar un mod con otro nombre.

## 0.1.30

### Añadido
- **Inazuma Eleven 1**: tu cartucho francés de Inazuma Eleven ya se reconoce y se prepara igual que IE2. Elígelo en el menú de juegos de arriba; tiene sus propias partidas, ajustes, mods, capturas y editor. Requiere el kit del juego 0.1.60, que el lanzador descarga automáticamente.
- **Navegación con teclado y mando**: las flechas o la cruceta se mueven entre botones, Intro (A) pulsa, Esc (B) cierra y Q / E (LB / RB) cambian de pestaña, tal como indican las ayudas en la parte inferior.
- **Galería: vista ampliada y borrado**: un doble clic (o Intro, A) muestra una captura en grande, y Supr (Y) la aparta tras confirmar.
- **Editor: más detalles de los partidos**: nivel del rival, campo, regla, música, parte en la que empieza el partido, pantalla VS y si el rival conserva los jugadores que has fichado.
- **Editor: precios de fichaje**: la ficha de cada jugador muestra y cambia el nivel al que se une y su coste en puntos de amistad.

### Cambiado
- **Cada ajuste del juego en un solo sitio**: pantalla, sonido, avance rápido, rebobinado y notificaciones de logros se ajustan ahora solo en el menú de pausa del juego, donde se aplican al instante. El lanzador conserva idioma, iconos de botones, copias de seguridad, actualizaciones, carpetas y Discord.
- **Partidas y mods por juego**: las partidas y mods de IE1 solo aparecen en IE1, y los de IE2 solo en IE2.

### Corregido
- **Partidas de otras regiones**: una partida creada con un cartucho español, europeo o de otra región aparece ahora en ambas ediciones de IE2 con una pequeña etiqueta que indica su cartucho.
- **Mando de Xbox por Bluetooth**: ahora muestra botones de Xbox en lugar de botones de PlayStation.
- **Botones que no hacían nada**: se han eliminado, y el botón de partida sobre los logros abre ahora la lista de partidas guardadas.
