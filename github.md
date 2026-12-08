# Guía básica de Git y GitHub para Kynex Player (`v0.8.0`)

Esta guía explica el flujo habitual desde PowerShell en Windows. Los comandos se ejecutan dentro de la carpeta del repositorio.

## 1. Conceptos básicos

- **Repositorio:** la carpeta del proyecto y su historial de cambios.
- **Git:** el programa que registra los cambios en tu computadora.
- **GitHub:** el sitio web donde puedes alojar una copia del repositorio.
- **`clone`:** descarga una copia del repositorio a tu computadora.
- **`add`:** selecciona los cambios que entrarán en el próximo commit.
- **`commit`:** guarda esos cambios en el historial local.
- **`push`:** sube los commits locales a GitHub.
- **`pull`:** descarga cambios que están en GitHub y los integra en tu copia.
- **Rama (`branch`):** una línea de trabajo independiente. `main` suele ser la rama principal.

Git y GitHub no son exactamente lo mismo: Git funciona en tu computadora; GitHub aloja repositorios y facilita compartirlos.

## 2. Clonar el repositorio por primera vez

En la página del repositorio de GitHub:

1. Pulsa **Code**.
2. Copia el enlace HTTPS.
3. Abre PowerShell y ejecuta:

```powershell
git clone https://github.com/USUARIO/REPOSITORIO.git
cd REPOSITORIO
```

Reemplaza el enlace y el nombre de la carpeta por los reales. `git clone` crea una copia local que queda vinculada al repositorio remoto.

Para comprobar la conexión:

```powershell
git remote -v
```

Normalmente verás el repositorio remoto con el nombre `origin`.

## 3. Guardar cambios y subirlos

Después de editar archivos:

```powershell
git status
```

Revisa la lista. Si ves archivos que no quieres publicar —por ejemplo, archivos temporales, contraseñas, caché, scripts privados (`scripts/`, `*.ps1`), `Antiguo Markdown/` o binarios que no deberían estar— **no ejecutes `git add .` todavía**.

Para preparar un archivo específico:

```powershell
git add src\main.rs
```

Para preparar todos los cambios de la carpeta del proyecto:

```powershell
git add .
```

Luego crea el commit:

```powershell
git commit -m "Describe brevemente el cambio"
```

Por ejemplo:

```powershell
git commit -m "Actualiza Kynex v0.8.0 y limpia warnings de compilación"
```

Por último, sube el commit a GitHub:

```powershell
git push
```

Si es el primer envío de una rama y Git te indica que no tiene seguimiento configurado, usa el comando que el mensaje sugiera. Para una rama `main`, normalmente sería:

```powershell
git push -u origin main
```

El mensaje de `git commit -m` es una descripción breve, no un comentario que se publica aparte en una conversación. El commit aparecerá en el historial del repositorio.

## 4. Diferencia entre `add`, `commit` y `push`

| Comando | Qué hace | ¿Aparece inmediatamente en GitHub? |
|---|---|---|
| `git add archivo` | Selecciona cambios para el próximo commit | No |
| `git commit -m "mensaje"` | Guarda los cambios en el historial local | No |
| `git push` | Sube los commits locales al repositorio remoto | Sí |

Puedes revisar el estado en cualquier momento:

```powershell
git status
```

## 5. Si añadí un archivo por error, pero aún no hice commit

Para quitar un archivo del grupo preparado, sin borrar el archivo de tu disco:

```powershell
git restore --staged ruta\al\archivo
```

Ejemplo:

```powershell
git restore --staged .env
```

Para quitar todos los archivos preparados:

```powershell
git restore --staged .
```

Después revisa:

```powershell
git status
```

No uses `git clean` como método para limpiar errores si no sabes exactamente qué borrará: puede eliminar archivos no controlados por Git.

## 6. Si hice un commit, pero todavía no lo subí

Si quieres corregir el commit más reciente, conserva los cambios en los archivos y vuelve a prepararlos:

```powershell
git reset --soft HEAD~1
```

Esto deshace el último commit local, pero deja sus cambios preparados para que puedas volver a crear el commit. Comprueba el resultado con:

```powershell
git status
```

Si solo quieres cambiar el mensaje del último commit:

```powershell
git commit --amend -m "Mensaje corregido"
```

Evita estas operaciones si no sabes si el commit ya fue enviado a GitHub. Cambiar commits ya publicados puede complicar el historial compartido.

## 7. Si el commit ya está en GitHub y quiero deshacerlo

La opción prudente es crear un nuevo commit que revierta el cambio:

```powershell
git revert HASH_DEL_COMMIT
git push
```

Para encontrar el identificador y el mensaje de los commits recientes:

```powershell
git log --oneline
```

Copia el identificador del commit que quieres revertir y reemplaza `HASH_DEL_COMMIT`. `git revert` conserva el commit original y agrega otro que deshace sus cambios; por eso suele ser más seguro que reescribir el historial de una rama compartida.

No uses `git push --force` para arreglar un commit publicado salvo que comprendas las consecuencias y estés seguro de que nadie más depende de esa rama.

## 8. Si quiero borrar un archivo del proyecto

### Borrarlo de la carpeta y registrar el borrado

```powershell
git rm ruta\al\archivo
git commit -m "Elimina archivo obsoleto"
git push
```

Ejemplo:

```powershell
git rm docs\archivo-antiguo.md
git commit -m "Elimina documentación obsoleta"
git push
```

### Dejar de seguirlo en Git, pero conservarlo en tu computadora

```powershell
git rm --cached ruta\al\archivo
```

Después añade la ruta a `.gitignore` y guarda ambos cambios:

```powershell
git add .gitignore
git commit -m "Deja de versionar archivo local"
git push
```

Esto sirve, por ejemplo, para un archivo de configuración local que no deba subirse. No pongas contraseñas, cookies ni claves dentro del repositorio.

**Importante:** borrar un archivo en un nuevo commit no lo elimina de commits anteriores. Si publicaste una contraseña, cookie, token o clave, revócala o cámbiala inmediatamente. Eliminarla del repositorio después no invalida el secreto ni garantiza que desaparezcan las copias existentes.

## 9. Qué son las ramas y cómo usar una rama de prueba

Puedes crear una rama para experimentar sin trabajar directamente sobre `main`:

```powershell
git switch -c nombre-de-la-rama
```

Ejemplo:

```powershell
git switch -c smtc-windows
```

Los commits que hagas quedarán en esa rama. Para subirla a GitHub por primera vez:

```powershell
git push -u origin smtc-windows
```

Para volver a `main`:

```powershell
git switch main
```

Las ramas permiten desarrollar una función aparte y luego integrarla en la rama principal. Son muy útiles para cambios grandes o arriesgados (por ejemplo, tocar `win_surface.rs`, `streaming.rs` o `live_chat.rs`): si algo sale mal, `main` sigue intacta.

## 10. Si quiero borrar una rama

### Borrar una rama local

Primero cambia a otra rama:

```powershell
git switch main
```

Después elimina la rama local:

```powershell
git branch -d nombre-de-la-rama
```

Git puede impedirlo si la rama tiene cambios que todavía no se integraron. No sustituyas `-d` por `-D` sin entender el aviso: `-D` fuerza el borrado y puede descartar trabajo local.

### Borrar una rama de GitHub

Si tienes permiso y la rama ya no se necesita:

```powershell
git push origin --delete nombre-de-la-rama
```

También puedes borrarla desde la página **Branches** del repositorio. No borres `main` como si fuera una rama cualquiera: normalmente es la rama predeterminada y debe conservarse. GitHub exige cambiar primero la rama predeterminada antes de poder eliminar la actual. En general, borra solo ramas de trabajo que ya no necesites.

Las ramas borradas asociadas a ciertos Pull Requests cerrados o fusionados pueden restaurarse desde el Pull Request.

## 11. Si solo quiero quitar un comentario o descripción

Depende de dónde esté:

- **Mensaje de un commit local que aún no subiste:** puedes corregir el último con `git commit --amend -m "Mensaje nuevo"`.
- **Mensaje de un commit que ya subiste:** para empezar, déjalo como está. Evita reescribir el historial publicado; si el problema es el cambio, usa `git revert`.
- **Comentario en un Pull Request o Issue:** abre la página en GitHub y utiliza las opciones del comentario para editarlo o eliminarlo, si tienes permiso.
- **Comentario dentro de un archivo:** edítalo como texto normal, luego usa `git add`, `git commit` y `git push`.

## 12. Si quiero borrar el repositorio entero

Borrar el repositorio es distinto de borrar una rama. Puede eliminar el proyecto alojado, su historial y otros elementos asociados. **No lo hagas para solucionar un archivo o un commit equivocado.**

Antes de eliminar un repositorio:

1. Descarga o conserva una copia local.
2. Comprueba que estás en el repositorio correcto.
3. Revisa si tiene colaboradores, Releases, Issues o datos que quieras conservar.
4. Busca en **Settings** la opción de eliminar el repositorio y lee cuidadosamente la confirmación que muestra GitHub.

GitHub permite restaurar algunos repositorios eliminados durante un período limitado, pero no conviene contar con esa posibilidad como respaldo.

## 13. `.gitignore`: qué se sube y qué no

El archivo `.gitignore` le dice a Git qué archivos ignorar. En **Kynex** se excluyen artefactos compilados, binarios externos, paquetes de release, scripts locales (`scripts/`, `*.ps1`) y respaldos (`Antiguo Markdown/`):

```gitignore
/target/
**/*.rs.bk
*.pdb
/Kynex.exe
*.exe
*.dll
*.so
*.dylib
*.msi
/dist_zips/
/dist/
*.zip
*.7z
SHA256SUMS.txt
/scripts/
*.ps1
/Antiguo Markdown/
*.log
```

Puntos a tener en cuenta:

- **`.gitignore` solo afecta a archivos que Git todavía no sigue.** Si un archivo ya fue subido antes, añadirlo al `.gitignore` no lo quita: primero hay que dejar de seguirlo con `git rm --cached ruta\al\archivo` (ver sección 8).
- **Binarios externos (`libmpv-2.dll`, `yt-dlp.exe`) y `Kynex.exe`:** `contributing.md` pide no subir binarios al código fuente. Se distribuyen en los paquetes de la Release (sección 14).
- **`dev_notes.md`:** se mantiene en el repositorio como documentación técnica pública.
- **`Cargo.lock` y `installer\Kynex.iss`:** conviene subirlos para fijar dependencias exactas y conservar la receta del instalador.

## 14. Publicar una versión (Release `v0.8.0`)

Las versiones descargables se publican en **Releases**, no dentro del código.

1. Compila y prueba (ver la lista de pruebas en `dev_notes.md`, sección 7):

```powershell
cargo build --release
```

2. Prepara los artefactos de distribución (sin subirlos a Git):
   - **Portable:** `Kynex-Desktop-Windows_0.8.0_x64.zip` (`Kynex.exe` + `libmpv-2.dll`) y `Kynex-Tools-Windows_0.8.0_x64.zip` (`yt-dlp.exe`).
   - **Instalador:** compilado desde `installer\Kynex.iss` con Inno Setup (`Kynex.Desktop_0.8.0_x64-setup.exe` / comprimido `.zip`).
   - **Verificación:** `SHA256SUMS.txt`.

3. Opcional: marca el commit con la etiqueta de versión y súbela:

```powershell
git tag v0.8.0
git push origin v0.8.0
```

4. En GitHub, ve a **Releases → Draft a new release**, elige la etiqueta `v0.8.0`, escribe una descripción breve de las novedades y adjunta los `.zip`, el instalador y `SHA256SUMS.txt`.

Antes de publicar binarios, revisa las licencias de las dependencias que redistribuyes.

## 15. Buenas prácticas para Kynex Player

- Ejecuta `git status` antes de `git add`.
- Añade archivos concretos cuando no estés seguro de qué incluye `git add .`.
- No subas `target/`, `dist_zips/`, `scripts/`, `*.ps1`, `Antiguo Markdown/`, binarios (`.exe`, `.dll`), claves, cookies ni archivos temporales de emotes o descargas.
- Mantén `Cargo.lock` para registrar las versiones exactas de las dependencias.
- Haz commits pequeños con mensajes claros que describan el cambio.
- Prueba el programa antes de subir cambios (`cargo build --release` sin errores ni warnings): reproducción local y por carpeta, subtítulos/audio, atajos, captura en Discord (*Aplicaciones* y *Pantalla*), editor de temas/persistencia y, si tocaste streaming o chat, URLs con `yt-dlp`, emotes y limpieza de temporales al cerrar.
- Usa una rama aparte para cambios que toquen `win_surface.rs`, renderizado, `streaming.rs` o `live_chat.rs`.
- Si trabajas desde más de un lugar, ejecuta `git pull` antes de empezar.
- No uses `git push --force` para resolver un problema normal.
- Conserva una copia de seguridad independiente de GitHub.

## 16. Flujo normal resumido

```powershell
git status
git add .
git commit -m "Describe brevemente el cambio"
git push
```

Si quieres revisar qué cambios contiene el siguiente commit antes de guardarlo:

```powershell
git diff --cached
```

Si aparece un archivo que no querías incluir, retíralo de lo preparado con `git restore --staged ruta\al\archivo`, revisa `git status` de nuevo y luego continúa.

---