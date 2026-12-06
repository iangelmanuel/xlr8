# Changelog

Todos los cambios relevantes de este proyecto se documentan en este archivo.
El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y [Semantic Versioning](https://semver.org/).

## [Unreleased]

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
