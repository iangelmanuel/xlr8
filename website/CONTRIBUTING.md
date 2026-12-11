# Contribuir a xlr8-website

Las contribuciones son bienvenidas siempre que mantengan el foco del proyecto: presentar **xlr8** con claridad, rapidez y fidelidad al producto real.

## Antes de abrir un cambio

1. Revisa [`AGENTS.md`](AGENTS.md) para respetar la arquitectura por features (`src/features/landingpage/` y `src/features/documentation/`).
2. Recuerda la regla estricta entre `components/` y `sections/`: `components/` solo se importa dentro de `sections/`, y únicamente `sections/` se importa en `src/pages/`.
3. Usa los helpers de `@/libs/dom` (`$`, `$opt`, `$$`, `on`, `show`, `hide`) en lugar de `document.querySelector` o `document.querySelectorAll` en archivos `.astro`.
4. Crea una rama descriptiva desde `main` (`feat/...`, `fix/...`, `docs/...`) y usa mensajes de commit claros ([Conventional Commits](https://www.conventionalcommits.org/)).

## Gestor de paquetes

Este repositorio usa **pnpm** exclusivamente (`packageManager` fijado en `package.json`). No generes `package-lock.json` ni `bun.lock`. Si agregas o actualizas dependencias, ejecuta `pnpm install` para mantener `pnpm-lock.yaml` sincronizado con CI.

## Validación local

Antes de abrir un Pull Request, ejecuta las mismas verificaciones que corren en CI:

```bash
pnpm sync
pnpm check
pnpm eslint
pnpm prettier:check
pnpm build
```

Si `prettier:check` reporta diferencias, ejecuta `pnpm prettier` y vuelve a verificar.

Un Pull Request debe describir qué cambió, por qué era necesario y qué validaciones se ejecutaron. Si el cambio afecta la interfaz, incluye capturas en modo claro/oscuro y móvil cuando corresponda.

## Licencia

Al contribuir, aceptas que el código aportado quede bajo [MIT](LICENSE) y que el contenido documental quede bajo [CC BY-NC-SA 4.0](LICENSE-CONTENT.md), salvo que se indique explícitamente lo contrario antes de integrar el cambio.
