# Registro de cambios sin spec

Cambios publicados por decisión directa del equipo, fuera del flujo de specs.
Cada entrada dice qué se hizo y por qué no tuvo spec.

## v0.16.0 — Rediseño visual

- **Estado:** Implementado (sin spec).
- **Fecha:** 2026-12-06.
- **Motivo:** cambios visuales pedidos directamente, versionados en una sola
  release.

### Qué incluye

1. Tema xlr8 Dark en negro puro (`#000000`) con grises neutros (sin tinte azul
   ni cálido); texto blanco, input `#ffffff`, textos secundarios `#ababab`.
2. xlr8 Light como su contraparte (fondo blanco, texto negro, grises neutros).
3. Paneles laterales: Sessions, Files y Changes se abren desde la barra
   superior, varios a la vez, a la izquierda o a la derecha (botón en su
   cabecera); lado, ancho y estado se guardan en la sesión
   (`layout.dock` en `session.json`, `src/ui/dock.rs`).
4. Sessions ocupa toda la altura izquierda; la línea de estado (shell, carpeta,
   rama) flota bajo la terminal, sin superficie ni borde.
5. Barra superior con Sessions, Files, Changes, Stats, Browser y Settings.
6. `+` abre siempre el menú con todos los perfiles (con sus logos).
7. Logos oficiales a color de cada herramienta (biblioteca svgl,
   `assets/brands/svg/`, empaquetados por `scripts/brands.py`), sin disco ni
   anillo en las sesiones.
8. Stats como vista en el lugar de la terminal (no modal): Overview, Commands,
   AI usage, Models y Tasks, con detalles al pasar el ratón; métrica de tareas
   (prompts enviados a los agentes) en `ai_usage.json` versión 2.
9. `Ctrl+V` pega en Windows y Linux (`paste_or_literal`; sin texto envía `^V`);
   reintentos cuando otro programa ocupa el portapapeles.
10. Hover en color (`accent`) en botones e iconos.
11. Logo nuevo (`scripts/logo.py` desde `assets/logo/xlr8-source.png`) con
    recursos de app, web y redes.

### Desviaciones y pendientes

- La disposición de los paneles no tiene clave en `config.json` ni página en
  Settings (anotado en `docs/ROADMAP.md`).
- WSL, Zsh y Fish siguen con el icono genérico.
