# AGENTS.md

Guía de arquitectura y convenciones para **xlr8-website** (landing page y documentación oficial de **xlr8**).

## Arquitectura del proyecto

### Features (`src/features/`)

El sitio se organiza por dominios funcionales dentro de `src/features/`, divididos inicialmente en dos apartados:

- `src/features/landingpage/` — Todo lo relacionado con la landing page principal.
- `src/features/documentation/` — Todo lo relacionado con el apartado de documentación.

Cada feature encapsula internamente su propia lógica, datos, estilos y piezas de interfaz, con una separación estricta entre `components/` y `sections/`:

- **`components/`**: bloques reutilizables e internos del feature.
  - Se pueden importar dentro de `sections/` o dentro de otros componentes del mismo feature.
  - **Nunca** se importan directamente dentro de `src/pages/`.
- **`sections/`**: bloques visuales definitivos de cada apartado.
  - Son el **único** tipo de módulo visual que se importa en `src/pages/`.
  - Cada página en `src/pages/` debe quedar como una **lista limpia y declarativa de secciones**, sin componentes sueltos ni lógica de presentación directa.

### Recursos globales (fuera de `src/features/`)

Todo lo compartido entre múltiples features vive en el nivel raíz de `src/`:

- `src/components/` — Componentes globales compartidos (por ejemplo, `seo/BaseHead.astro`, `seo/JsonLd.astro`, navegación o primitivos globales).
- `src/libs/` — Lógica y utilidades globales reutilizables (`dom.ts`, `clipboard.ts`, `storage.ts`, `seo.ts`).
- `src/config/` — Configuración e identidad global (`site.ts`).
- `src/layouts/` — Layouts raíz (`Layout.astro`).
- `src/styles/` — Hoja de estilos global (`global.css`).

## Interactividad y UI (Preact)

- **Usar siempre Preact, nunca React**, cuando un componente necesite reactividad en el cliente (por ejemplo, demos interactivas, filtros dinámicos o islas con estado complejo).
- Mantener el contenido estático en componentes `.astro` y reservar islas de Preact (`*.tsx` con directivas `client:visible` / `client:idle` / `client:load`) solo para las piezas que realmente requieren estado interactivo.
- Nunca instalar `react`, `react-dom` ni `@astrojs/react`.

## Utilidades JavaScript y scripts en `.astro`

Las utilidades globales en `src/libs/` siguen las convenciones de `angel-library`:

- **DOM (`@/libs/dom`) — Obligatorio**:
  - **No usar** `document.querySelector` ni `document.querySelectorAll` directamente en archivos `.astro` ni en scripts de cliente.
  - Usar siempre `$()` (elemento requerido), `$opt()` (elemento opcional) y `$$()` (lista de elementos como array real).
  - Para visibilidad, eventos y observers, usar `show()`, `hide()`, `getCssVar()`, `on()`, `onAll()`, `onVisible()`, `onResize()` y `onMutation()`.
- **Portapapeles (`@/libs/clipboard`)**:
  - Usar `copyToClipboard()`, `readFromClipboard()` e `isClipboardSupported()` para copiar comandos o bloques de código.
- **Almacenamiento (`@/libs/storage`)**:
  - Usar `getStorageItem()`, `setStorageItem()`, `removeStorageItem()` e `isStorageAvailable()` para preferencias en `localStorage`/`sessionStorage`.

## Diseño y skills

- El proyecto usa únicamente la skill **Impeccable** (con sus hooks y utilidades) para diseño, auditoría y pulido de interfaz.
- No se utilizan las skills `spec` ni `spec-impl` en este repositorio.
- Todas las carpetas locales de skills, agentes y hooks (`.agents/`, `.claude/`, `.codex/`, `.github/agents/`, `.github/hooks/`, `.github/skills/`, etc.) se mantienen excluidas en `.gitignore`.

## Verificación obligatoria

Antes de cerrar cambios o hacer commit, ejecutar:

```bash
pnpm sync
pnpm check
pnpm eslint
pnpm prettier:check
pnpm build
```

## Development

When starting the dev server, use background mode:

```
astro dev --background
```

Manage the background server with `astro dev stop`, `astro dev status`, and `astro dev logs`.

## Documentation

Full documentation: https://docs.astro.build

Consult these guides before working on related tasks:

- [Adding pages, dynamic routes, or middleware](https://docs.astro.build/en/guides/routing/)
- [Working with Astro components](https://docs.astro.build/en/basics/astro-components/)
- [Using React, Vue, Svelte, or other framework components](https://docs.astro.build/en/guides/framework-components/)
- [Adding or managing content](https://docs.astro.build/en/guides/content-collections/)
- [Adding styles or using Tailwind](https://docs.astro.build/en/guides/styling/)
- [Supporting multiple languages](https://docs.astro.build/en/guides/internationalization/)
