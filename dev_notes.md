# Kynex Player (`v0.8.0`) — Notas técnicas y guía de mantenimiento

Manual interno de arquitectura, compilación, empaquetado y desarrollo de **Kynex**, reproductor multimedia y de streams en Rust con interfaz GPUI y renderizado mediante `libmpv`.

> Este documento describe la arquitectura vigente del proyecto. Antes de cambiar valores, rutas o firmas de módulos, verifica el código fuente actual en `src/`.

---

## 1. Arquitectura y decisiones clave

### Renderizado directo por GPU

En Windows, `libmpv` dibuja en una ventana nativa vinculada a la ventana principal de GPUI. El identificador de la ventana (`HWND`) se pasa a `mpv` mediante `wid`, evitando copiar fotogramas a la CPU.

Configuración base documentada:

- `vo = "gpu"`
- `hwdec = "auto-safe"`
- `profile = "fast"`
- `scale = "bilinear"`

### Superficie de video como ventana hija (`WS_CHILD`)

La superficie donde dibuja `mpv` es una ventana **hija** de la ventana principal de GPUI (`src/win_surface.rs`).

| Aspecto | Antes (`WS_POPUP`) | Actual (`WS_CHILD`) |
|---|---|---|
| Posición | Seguir la ventana con `ClientToScreen` + `SetWindowPos` | Automática: Windows mueve las hijas con el padre |
| Tamaño | `WM_MOVE`, `WM_SIZE`, `WM_WINDOWPOSCHANGED` | `WM_SIZE`, `WM_EXITSIZEMOVE`, `WM_WINDOWPOSCHANGED` |
| Barra y menús sobre el video | Recortes con `SetWindowRgn` | Elementos normales de GPUI dibujados encima |
| Mouse y rueda | Contadores atómicos leídos por el worker | GPUI recibe los eventos directamente |
| Captura "Aplicaciones" (Discord / OBS) | No mostraba el video | Funciona correctamente |

**Piezas que hacen que funcione:**

1. **`WS_CLIPCHILDREN`** en la ventana principal: evita pintar sobre la zona ocupada por la superficie hija.
2. **`WS_CHILD | WS_CLIPSIBLINGS`** en la superficie, creada oculta y controlada con `set_visible`.
3. **`WM_NCHITTEST` → `HTTRANSPARENT`** en la superficie: los eventos de ratón atraviesan la superficie hacia GPUI.
4. **Ventana de GPUI transparente** (`WindowBackgroundAppearance::Transparent`) y fondo del `root` transparente mientras hay video (`has_media == true`). Cuando no hay video, se usa el fondo del tema activo.
5. **Subclass de `WndProc`** para escuchar `WM_SIZE` (ignorando `SIZE_MINIMIZED`), `WM_EXITSIZEMOVE` y `WM_WINDOWPOSCHANGED` y redimensionar la superficie al área cliente.

### Paneles, barra y menús sobre el video

No se realizan recortes de región (`SetWindowRgn`). La barra inferior de controles, el menú de pistas y subtítulos, el panel de lista de reproducción, el panel de historial/biblioteca, el chat en vivo, los modales (atajos, streaming, progreso de carpeta, descarga temporal) y el editor de temas son elementos de GPUI renderizados encima de la superficie transparente.

### Worker separado y sincronización con GPUI

- Un hilo secundario consulta periódicamente propiedades de `mpv` (tiempo de reproducción, duración, estado de pausa, `track-list`, fin de archivo para *Auto-Next*) y comparte los datos mediante `Arc<Mutex<SharedState>>`.
- `ignore_worker_until` evita que el worker sobrescriba cambios recientes iniciados por el usuario (por ejemplo, al hacer *scrubbing* o cambiar volumen).
- Un bucle asíncrono en GPUI sincroniza el estado del worker con la interfaz, gestiona la ocultación automática de la barra por inactividad del cursor y dispara el avance automático o las notificaciones `EN VIVO`.

### Subtítulos y OSD

Los subtítulos mantienen `sub-use-margins = "no"` y ajustan su margen vertical (`sub-margin-y`) dinámicamente mediante `sync_subtitle_position` según la visibilidad de la barra inferior: sobre el borde negro inferior cuando la barra está oculta, y por encima de la barra cuando aparece. El OSD utiliza `show-text` con `osd-bar = "no"`. Además, el reproductor soporta *presets* de estilo de subtítulos y selección de fuentes.

---

## 2. Tecnologías y estructura modular del proyecto

**Stack:** Rust Edition `2024`, toolchain `stable-x86_64-pc-windows-msvc`, GPUI, `libmpv` cargado dinámicamente mediante `libloading`, `raw-window-handle`, `windows-sys`, `winresource`, `serde` / `serde_json`.

Estructura versionada en el repositorio (excluyendo `target/`, `dist_zips/`, `scripts/`, `*.ps1`, `Antiguo Markdown/` y binarios):

```text
Kynex/
├── .github/
│   └── FUNDING.yml
├── installer/
│   └── Kynex.iss               # Receta Inno Setup para el instalador Windows
├── Cargo.toml                  # Dependencias y perfil release (v0.8.0)
├── Cargo.lock                  # Versiones bloqueadas
├── build.rs                    # Ícono y metadatos de Windows
├── icon.ico                    # Ícono de la aplicación
├── LICENSE                     # Licencia del proyecto
├── readme.md                   # Documentación pública
├── contributing.md             # Reglas de contribución
├── dev_notes.md                # Este manual técnico
├── github.md                   # Guía de Git y GitHub
├── kynex_roadmap.md            # Hoja de ruta
├── .gitignore
└── src/
    ├── main.rs                 # Ventana GPUI, estado principal KynexApp, eventos y orquestación
    ├── mpv_engine.rs           # FFI dinámico con libmpv-2.dll, comandos, propiedades, pistas y OSD
    ├── win_surface.rs          # Ventana hija Win32 (WS_CHILD), WndProc y redimensionado
    ├── palette.rs              # Espacios de color (OKLCH/HSV/RGB), armonías, randomize y contraste WCAG
    ├── config.rs               # Configuración persistente de usuario y atajos de teclado
    ├── playlist.rs             # Escaneo de carpetas/subcarpetas, orden natural y extensiones de video
    ├── playback_store.rs       # Persistencia "Watch Later" (posición por archivo/carpeta)
    ├── streaming.rs            # Validación y clasificación de URLs de streaming
    ├── stream_controller.rs    # Orquestación de conexión de streams, búsqueda y descargas temporales
    ├── stream_cache.rs         # Caché de resoluciones recientes de streams
    ├── temp_video_cache.rs     # Descarga temporal "Sin cortes" con yt-dlp
    ├── browser_cookies.rs      # Detección segura de cookies de navegador
    ├── yt_search.rs            # Buscador integrado (YouTube, Twitch y Kick)
    ├── url_dialog.rs           # Diálogo de URL, búsqueda y descargas temporales
    ├── live_chat.rs            # Chat en vivo Twitch/Kick/YouTube y gestión de emotes (32x32)
    ├── live_monitor.rs         # Monitor en segundo plano de canales EN VIVO y banners de aviso
    ├── ad_mitigation.rs        # Mitigación de anuncios y control de proxy HLS
    ├── twitch_proxy.rs         # Proxy HLS local para Twitch
    └── ui/                     # Componentes visuales GPUI desacoplados
        ├── mod.rs
        ├── context_menu.rs     # Menú contextual (incluye "Personalizar apariencia…")
        ├── theme_editor.rs     # Editor visual de temas en tiempo real (Crear/Editar/Eliminar)
        ├── theme_selector.rs   # Selector rápido de temas
        ├── playlist_panel.rs   # Panel lateral de lista, pestañas y sincronización de campanita/estrella
        ├── tracks_menu.rs      # Menú flotante de pistas de audio, subtítulos y presets
        ├── history_library_modal.rs # Modal de historial, biblioteca y avisos EN VIVO
        ├── folder_progress_modal.rs # Modal Continuar / Reiniciar al abrir carpetas
        ├── temp_download_dialog.rs  # Selector de calidad/límite para "Sin cortes"
        ├── live_chat_panel.rs  # Panel de chat en vivo con renderizado de emotes
        ├── controls_bar.rs     # Barra inferior de controles y timeline
        ├── overlays.rs         # Overlays de carga, toasts y alertas
        └── icons.rs            # Iconos vectoriales
```

---

## 3. Funcionalidades implementadas

### Reproducción local y carpetas
- **Formatos soportados:** `.mp4`, `.mov`, `.mkv`, `.avi`, `.webm`, `.wmv` y demás contenedores compatibles con `libmpv` (tanto por archivo suelto, arrastrar y soltar, línea de comandos/"Abrir con", o escaneo recursivo de carpetas en `src/playlist.rs`).
- **Carpetas inteligentes:** Orden natural de episodios/archivos, detección de progreso previo (*Continuar* vs. *Reiniciar* con `reset_paths_progress`) y avance automático (**Auto-Next**).
- **Reanudación persistente ("Watch Later"):** `src/playback_store.rs` guarda el punto de reproducción y muestra el aviso de **Reanudar** al iniciar sesión.

### Audio, subtítulos y controles
- **Subtítulos externos:** `.srt`, `.ass`, `.ssa`, `.vtt`, `.sub`, `.idx` y `.lrc` mediante arrastrar y soltar o selector asíncrono (`cx.prompt_for_paths`).
- **Estilos, pistas y posición:** Menú flotante para pistas de audio/subtítulos, presets visuales y fuentes, con ajuste automático sobre el borde inferior o sobre la barra de controles.
- **Volumen y atajos:** Rueda del ratón y atajos de teclado personalizables y persistentes (`src/config.rs`), con volumen hasta `200 %`.

### Streaming, búsqueda, chat y monitor `EN VIVO`
- **Resolución de URLs (`yt-dlp`):** Reproducción de enlaces con selector de calidad y respaldo automático con cookies del navegador si la plataforma lo requiere.
- **Búsqueda integrada:** Búsqueda automática y filtros en **YouTube**, **Twitch** y **Kick**.
- **Mitigación de cortes / anuncios:** Proxy HLS para Twitch y modo temporal **"Sin cortes"** para descarga/búfer controlado.
- **Chat en vivo:** Panel para Twitch, Kick y YouTube con emotes de tamaño configurable (`32x32` por defecto) y limpieza automática de archivos temporales al cerrar el chat/app.
- **Monitor `EN VIVO`:** Avisos con nombre del streamer, estado de campanita/estrella sincronizado y banner sobre la lista.

### Temas y personalización visual
- **Temas integrados + JSON custom:** 8 temas predefinidos y soporte para temas personalizados guardados en disco.
- **Editor en tiempo real:** Accesible desde el menú contextual (*Personalizar apariencia…*), con soporte para crear, editar y eliminar temas, sliders **OKLCH / HSV / RGB**, generación de armonías, *Randomize* y validación de contraste **WCAG**.

---

## 4. Compatibilidad con Linux y macOS

La lógica de la aplicación es mayormente portable, pero la superficie nativa de Windows requiere reemplazo por plataforma:

1. **Carga de `libmpv`:** Usar carga condicional en `src/mpv_engine.rs` (`libmpv.so.2` en Linux, `libmpv.2.dylib` en macOS).
2. **Superficie nativa:**
   - **X11:** Obtener el identificador con `raw-window-handle`, crear ventana hija con Xlib y pasar `wid` a `mpv`.
   - **Wayland / macOS:** La incrustación con `wid` no funciona igual en Wayland; la solución definitiva multiplataforma es migrar a `mpv_render_context` (textura compartida GPU).
3. **Dependencias:** Mover `windows-sys` y `winresource` a `[target.'cfg(windows)'.dependencies]` / `build-dependencies`.

---

## 5. Compilación y distribución en Windows (`v0.8.0`)

### Requisitos de compilación

1. Rust (`stable-x86_64-pc-windows-msvc`).
2. Visual Studio Build Tools (carga de trabajo C++).
3. `libmpv-2.dll` (`x86_64`) e `icon.ico` para ejecución local.
4. Compilar en release (debe compilar limpio sin errores ni warnings del crate `kynex`):

```powershell
cargo build --release
```

### Paquete portátil e instalador

- **Portátil:** empaquetar `target\release\Kynex.exe` junto con `libmpv-2.dll` (y `yt-dlp.exe` para streaming/búsqueda/`Sin cortes` listo para usar).
- **Instalador Windows:** compilar `installer\Kynex.iss` con Inno Setup 6 (`ISCC.exe`) teniendo los binarios listos para generar `Kynex.Desktop_0.8.0_x64-setup.exe`.
- **Integridad:** generar `SHA256SUMS.txt` con los hashes de los artefactos publicados en GitHub Releases.

---

## 6. Reglas para futuras modificaciones

1. **Mantener el renderizado mediante `wid` (hasta una eventual migración a `mpv_render_context`):** No sustituirlo por copias de fotogramas a CPU.
2. **Mantener las consultas periódicas y llamadas de red fuera del hilo UI:** `mpv`, `yt-dlp`, chat y monitor `EN VIVO` deben ejecutarse en hilos secundarios o tareas asíncronas.
3. **Usar diálogos asíncronos:** Emplear `cx.prompt_for_paths` en lugar de diálogos bloqueantes en eventos de ratón.
4. **Mantener la superficie de video como `WS_CHILD`:** No volver a `WS_POPUP` ni a `SetWindowRgn`.
5. **No pintar un fondo opaco en el `root` mientras `has_media` sea `true`:** El fondo transparente permite ver el video.
6. **Limpieza de archivos temporales:** Cualquier caché temporal de emotes o descargas `"Sin cortes"` debe limpiarse al cerrar la sesión o al cerrar el chat.
7. **Modularidad:** Mantener los componentes de interfaz en `src/ui/` y la lógica de dominio en módulos dedicados, evitando sobrecargar `src/main.rs`.

---

## 7. Pruebas manuales antes de publicar

1. Ejecutar `cargo build --release` y confirmar 0 errores y 0 warnings en `kynex`.
2. Abrir Kynex y comprobar que la ventana carga con el último tema/atajos persistidos.
3. Reproducir videos locales (`.mp4`, `.mkv`, `.webm`, etc.) y cargar una carpeta con subcarpetas; verificar orden natural, *Auto-Next* y modal *Continuar/Reiniciar*.
4. Verificar subtítulos (embebidos y externos), cambio de presets/fuentes y posición sobre el borde inferior / sobre la barra.
5. Comprobar pausa, scrubbing en barra de progreso, volumen (`0%–200%`), mute y atajos personalizados.
6. Redimensionar, maximizar, minimizar/restaurar y alternar pantalla completa (`F` / `ESC`).
7. Probar **Discord → Aplicaciones → Kynex** y **Pantalla**; el video debe verse en ambos.
8. Abrir *Personalizar apariencia…*, crear/editar/eliminar un tema personalizado y confirmar que persiste tras reiniciar.
9. Si se modificó streaming/chat: probar una URL con `yt-dlp`, selector de calidad, chat con emotes (`32x32`), notificaciones `EN VIVO` y verificar que los temporales se limpian al cerrar.

---

## 8. Problemas conocidos y qué revisar

- **El video sale negro dentro de la app:** La transparencia del `root` no se está aplicando (`WindowBackgroundAppearance::Transparent` o fondo opaco cuando `has_media == true`).
- **El mouse o la rueda no responden sobre el video:** Revisa `WM_NCHITTEST` → `HTTRANSPARENT` en `src/win_surface.rs`.
- **Discord muestra una miniatura vieja:** Cierra y vuelve a abrir el selector de ventanas de Discord.
- **Un solo video por proceso:** `src/win_surface.rs` usa estado global Win32; soportar múltiples ventanas requiere migrar a `mpv_render_context`.
- **Fallo al resolver URLs:** Verificar que `yt-dlp.exe` esté actualizado y accesible en el `PATH` o junto a `Kynex.exe`.

---

## 9. Estado frente a ideas futuras

- **Ya implementadas (`v0.8.0`):** Selector y editor de temas en tiempo real, lista de reproducción con carpetas y *Auto-Next*, persistencia *Watch Later* / historial / biblioteca, atajos personalizables, streaming (`yt-dlp` + búsqueda + calidades + *Sin cortes*), chat en vivo con emotes, monitor `EN VIVO` e instalador Inno Setup (`installer/Kynex.iss`).
- **Pendientes / Próximas etapas (ver `kynex_roadmap.md`):** Selector de capítulos en barra/menú, vista previa de miniaturas al pasar el mouse (*thumbnail scrubbing*), shaders GLSL (*Anime4K* / *FSRCNNX*), HDR tone-mapping automático, paleta de comandos (`Ctrl+P`), controles multimedia de Windows (SMTC), asociación de archivos y migración a `mpv_render_context`.


---

