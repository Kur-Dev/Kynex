# 🚀 Hoja de Ruta: Kynex Media Player (`v0.8.0`)

**Kynex** ya superó la etapa de reproductor minimalista experimental: en su versión **0.8.0** combina un pipeline *zero-copy* sobre `libmpv`, una interfaz nativa acelerada por GPU con **GPUI**, reproducción inteligente por carpetas, streaming con `yt-dlp`, chat en vivo con emotes, monitor `EN VIVO`, un editor visual de temas en tiempo real y distribución en formato **portable + instalador Windows (`installer/Kynex.iss`)**.

Este documento marca **lo que ya está completado** y define las **próximas fases** para convertir a Kynex en un reproductor de referencia en Windows (y a futuro multiplataforma).

---

## ✅ Completado (Base actual de Kynex `v0.8.0`)

- [x] **Motor *Zero-Copy* + Superficie `WS_CHILD`:** Renderizado directo en GPU (`vo=gpu`, `hwdec=auto-safe`), ventana transparente de GPUI y compatibilidad total con captura de ventana (Discord → *Aplicaciones* / OBS).
- [x] **Reproducción Local y Carpetas Inteligentes:** Soporte para `.mp4`, `.mov`, `.mkv`, `.avi`, `.webm`, `.wmv` y más; escaneo recursivo de subcarpetas, orden natural, modal *Continuar / Reiniciar* y avance automático (*Auto-Next*).
- [x] **Persistencia *Watch Later*, Historial y Biblioteca:** Guardado automático de posición entre sesiones (`Reanudar`), historial persistente y gestión de favoritos.
- [x] **Audio y Subtítulos Avanzados:** Cambio de pistas al vuelo, carga de subtítulos externos, *presets* visuales y fuentes, posicionamiento dinámico sobre el borde inferior o sobre la barra de controles (`sub-use-margins=no` + `sub-margin-y`) y boost de volumen hasta `200%`.
- [x] **Streaming, Búsqueda y Modo *Sin cortes*:** Resolución de URLs con `yt-dlp` (y fallback de cookies), buscador integrado con filtros para **YouTube, Twitch y Kick**, selector de calidad, proxy HLS para Twitch y descarga temporal controlada *Sin cortes*.
- [x] **Chat en Vivo y Monitor `EN VIVO`:** Panel de chat de Twitch y Kick con emotes configurables (`32x32` por defecto y limpieza automática al cerrar), más notificaciones en segundo plano de canales en vivo con campanita/estrella sincronizadas.
- [x] **Temas, Editor en Vivo y Atajos Persistentes:** 8 temas integrados + temas JSON propios, editor en tiempo real (*Personalizar apariencia…* con OKLCH/HSV/RGB, armonías, *Randomize* y contraste WCAG) y modal de atajos remapeables.
- [x] **Instalador Windows y Paquete Portable:** Script de Inno Setup (`installer/Kynex.iss`) para generar el instalador `.exe` y distribución portable con `Kynex.exe`, `libmpv-2.dll`, `yt-dlp.exe` y verificación `SHA256SUMS.txt`.

---

## 🚧 Próximas Fases

### Fase 1 — Integración Nativa con Windows *(Corto plazo · Alto impacto)*

- [ ] **SMTC (System Media Transport Controls):** Integrar las APIs multimedia de Windows 10/11 para que funcionen las teclas físicas del teclado (Play/Pause, Siguiente, Anterior) y aparezca el título/carátula en el panel de volumen del sistema.
- [ ] **Asociación de Archivos y Menú Contextual:** Opción interna o integración en `installer/Kynex.iss` para registrar Kynex como reproductor predeterminado de `.mkv`, `.mp4`, `.webm`, etc., y añadir *"Abrir con Kynex"* en carpetas.

---

### Fase 2 — Reproducción de Próxima Generación *(Mediano plazo)*

- [ ] **Control de Velocidad (`0.25x` – `4.0x`):** Selector rápido en la barra y atajos para cambiar velocidad manteniendo el tono de audio (*pitch correction*).
- [ ] **Capítulos en Barra y Menú:** Leer `chapter-list` desde `libmpv`, mostrar marcadores visuales en la línea de tiempo y permitir saltar entre capítulos.
- [ ] **Vista Previa en la Línea de Tiempo (*Thumbnail Scrubbing*):** Generar miniaturas ligeras en segundo plano al pasar el cursor sobre la barra de progreso.
- [ ] **Perfiles de Escalado y Calidad (Shaders GLSL):** Selector rápido en la UI para activar shaders de `libmpv` como *Anime4K*, *FSRCNNX* o *Bilateral* en tiempo real sobre la GPU.
- [ ] **HDR Tone-Mapping Automático:** Activar `target-colorspace-hint=yes` y `tone-mapping=bt.2446a` para que contenido 4K HDR se vea con colores fieles en monitores SDR sin ajustes manuales.
- [ ] **Normalización de Audio y Ecualizador (*Loudnorm*):** Modo rápido para nivelar diálogos bajos vs. explosiones o streams con audio desparejo.

---

### Fase 3 — Productividad y UX *"Zero-Friction"*

- [ ] **Paleta de Comandos (`Ctrl + P`):** Buscador rápido flotante (estilo Zed) para cambiar pistas, velocidad, shaders, temas o abrir historial sin navegar por menús.
- [ ] **Modo *Siempre Visible* (*Always on Top*) y Mini-Player (PiP):** Fijar la ventana encima de otras apps o colapsarla a un tamaño compacto para ver streams/videos mientras trabajás.
- [ ] **Sincronización Rápida de Subtítulos/Audio (`±0.1s`):** Botones y atajos directos para corregir desfasajes al vuelo con feedback en OSD.
- [ ] **Captura de Fotograma (*Screenshot*):** Guardar el frame actual limpio (sin barra ni UI) con un clic o atajo.

---

### Fase 4 — El Salto Arquitectónico: `mpv_render_context` *(Largo plazo)*

Actualmente Kynex utiliza una ventana hija Win32 (`WS_CHILD` con `wid`). Aunque es muy eficiente y compatible con Discord/OBS, limita la app a **una ventana por proceso** y a **Windows**.

- [ ] **Migrar a `mpv_render_context` (D3D11 / OpenGL / Vulkan):** Renderizar los fotogramas de `mpv` directamente en una textura de GPU compartida dentro de GPUI.
- **Qué desbloquea:**
  1. **Multi-instancia real:** Abrir múltiples ventanas de video simultáneas en un mismo proceso.
  2. **Multiplataforma nativa (Linux / macOS / Wayland):** Funciona igual en Windows, macOS (Metal) y Linux (incluido **Wayland**, donde `wid` no aplica).
  3. **Efectos de UI avanzados:** Desenfoque real (*acrylic/mica*) detrás de barras y paneles sobre el video en movimiento.

---

### Fase 5 — Distribución y Ecosistema (CI/CD)

- [ ] **Empaquetado Automatizado (GitHub Actions):** Flujo de CI/CD que compile `Kynex.exe` con optimizaciones de release, incluya `libmpv-2.dll` y `yt-dlp.exe`, compile `installer/Kynex.iss` y publique los `.zip` portables, el instalador y `SHA256SUMS.txt` en cada *Release*.
- [ ] **Passthrough avanzado (`mpv.conf` opcional):** Permitir a usuarios expertos cargar flags directos de `mpv` sin complicar la configuración visual estándar.

---