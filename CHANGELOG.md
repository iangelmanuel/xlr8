# Changelog

Todos los cambios relevantes de este proyecto se documentan en este archivo.
El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.4.0] - 2026-12-07

### Added

- Componente visual de cabecera para el blog (`src/features/blog/components/BlogHeaderVisual.astro`) y animaciones dedicadas (`src/features/blog/scripts/animations.ts`) integradas en `BlogOverviewSection.astro` y `BlogPostSection.astro`.
- Imagen de vista previa del sitio (`public/preview.webp`) añadida al `README.md`.
- Precarga de fuentes locales WOFF2 (`rel="preload"`) en `Layout.astro` y Starlight, junto con cabeceras de caché inmutable para `/fonts/*` en `vercel.json`.
- Configuración de Starlight extraída a `src/config/starlight.ts` (`STARLIGHT_CONFIG` tipada con `StarlightUserConfig`), incluyendo el script de redirección automática de idioma.

### Changed

- Rediseño de `src/components/Footer.astro` con navegación ampliada y soporte completo de localización.
- Estrategia `font-display` actualizada en `src/styles/global.css` y `src/styles/starlight.css` para mejorar el rendimiento de carga tipográfica.
- Simplificación de `astro.config.mjs` delegando la configuración de Starlight a `src/config/starlight.ts`.

### Removed

- Archivos `.gitkeep` sin uso en `src/features/documentation/components/` y `src/features/landingpage/`.

## [0.3.0] - 2026-12-06

### Added

- Internacionalización completa (**i18n**) en inglés (ruta raíz) y español (`/es/`) para la landing page, la documentación en Starlight y el blog.
- Utilidades de localización (`src/libs/i18n.ts`), metadatos por idioma en `src/config/site.ts` (`SITE_I18N` y `getSiteLocaleMeta`) y diccionarios de Starlight (`src/content/i18n/en.json`, `src/content/i18n/es.json`).
- Selector de idioma en `Navbar.astro` y `StarlightLanguageSelect.astro`, además de redirección automática según idioma del navegador o zona horaria.
- Rutas localizadas (`/es/`, `/es/blog/`, `/es/blog/[slug]`, `/es/docs/...`), colección de blog dividida por idioma (`src/content/blog/en/` y `src/content/blog/es/`), documentación traducida en `src/content/docs/es/` y soporte multilingüe en `BaseHead.astro`, `seo.ts` y `sitemap.xml.ts`.

## [0.2.0] - 2026-12-06

### Added

- Landing page completa de **xlr8** con secciones dedicadas (`HeroSection`, `SpeedSection`, `HowItWorksSection`, `PerformanceSection`, `CustomizeSection`, `PortableSection`, `TechStackSection`, `WhyXlr8Section`, `ClosingSection`), datos centralizados (`src/features/landingpage/data/landing.ts`) y mosaico animado del logo (`HeroLogoMosaic.astro`).
- Islas interactivas con **Preact** (`TerminalDemo.tsx`, `FeatureShowcase.tsx`, `PerformanceBenchmarks.tsx`, `ThemePlayground.tsx`, `ExportFlowDemo.tsx`) y animaciones con **GSAP** (`src/features/landingpage/scripts/animations.ts`).
- Documentación oficial integrada con **Astro Starlight** (`@astrojs/starlight`), estilos en modo oscuro (`src/styles/starlight.css`) y overrides de componentes (`StarlightSiteTitle.astro`, `StarlightThemeProvider.astro`, `StarlightThemeSelect.astro`).
- Sección de blog / notas de versión (`src/features/blog/`, `src/pages/blog/`) con entradas de `v0.1.0` a `v0.16.0` y enrutamiento dinámico.
- Navegación global (`Navbar.astro`), pie de página (`Footer.astro`) y fuentes locales Geist (`Geist-Variable.woff2`, `GeistMono-Variable.woff2`, `GeistPixel-Square.woff2`).

### Fixed

- Reordenamiento de `INITIAL_TABS` en `TerminalDemo.tsx` para mantener una estructura consistente de pestañas.

## [0.1.0] - 2026-12-06

### Added

- Estructura base del proyecto Astro con TypeScript estricto y alias `@/*`.
- Arquitectura modular por features en `src/features/landingpage/` y `src/features/documentation/` con separación estricta entre `components/` y `sections/`, documentada en `AGENTS.md`.
- Utilidades globales de cliente en `src/libs/` (`dom.ts` con `$`, `$opt`, `$$`, eventos y observers; `clipboard.ts`; `storage.ts`).
- Tailwind CSS 4 integrado vía `@tailwindcss/vite`.
- Prettier (con plugins de Astro, orden de imports y Tailwind) y ESLint plano (`eslint.config.mjs`).
- Workflow de GitHub Actions (`.github/workflows/ci.yml`) con verificación paralela de `check`, `eslint`, `prettier:check` y `build`.
- Configuración centralizada de identidad y SEO (`src/config/site.ts`), `BaseHead.astro`, `JsonLd.astro`, `src/libs/seo.ts`, `manifest.webmanifest`, `robots.txt` y `sitemap.xml`.
- Recursos públicos de marca de **xlr8** (`icon.svg`, favicons, `brand/logo.png`, `opengraph-image.png`).
- Documentación y archivos del repositorio (`README.md`, `AGENTS.md`, `LICENSE`, `LICENSE-CONTENT.md`, `CONTRIBUTING.md`, `SECURITY.md`, `.editorconfig`, `.env.example`).
