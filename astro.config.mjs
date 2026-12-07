// @ts-check
import { defineConfig } from "astro/config"
import preact from "@astrojs/preact"
import starlight from "@astrojs/starlight"
import tailwindcss from "@tailwindcss/vite"

export default defineConfig({
  site: "https://xlr8-website.vercel.app",
  output: "static",
  trailingSlash: "never",
  compressHTML: true,
  integrations: [
    preact({ include: ["**/*.tsx", "**/*.jsx"] }),
    starlight({
      title: "xlr8 Docs",
      description:
        "Documentación oficial completa de xlr8 — la terminal todo en uno, acelerada por GPU y escrita en Rust.",
      favicon: "/favicon.svg",
      defaultLocale: "root",
      locales: {
        root: {
          label: "Español",
          lang: "es"
        }
      },
      logo: {
        src: "./src/assets/xlr8-logo.svg",
        alt: "xlr8"
      },
      social: [
        {
          icon: "github",
          label: "GitHub",
          href: "https://github.com/iangelmanuel/xlr8"
        }
      ],
      customCss: ["./src/styles/starlight.css"],
      components: {
        SiteTitle:
          "./src/features/documentation/components/StarlightSiteTitle.astro",
        ThemeProvider:
          "./src/features/documentation/components/StarlightThemeProvider.astro",
        ThemeSelect:
          "./src/features/documentation/components/StarlightThemeSelect.astro"
      },
      sidebar: [
        {
          label: "Primeros pasos",
          items: [
            { label: "Introducción a xlr8", slug: "docs" },
            {
              label: "Instalación y compilación",
              slug: "docs/primeros-pasos/instalacion"
            },
            {
              label: "Inicio rápido",
              slug: "docs/primeros-pasos/inicio-rapido"
            }
          ]
        },
        {
          label: "Uso diario y funciones",
          items: [
            {
              label: "Interfaz, pestañas y paneles",
              slug: "docs/uso-diario/interfaz-y-paneles"
            },
            {
              label: "Bloques y editor multilínea",
              slug: "docs/uso-diario/bloques-y-editor"
            },
            {
              label: "Historial y autocompletado",
              slug: "docs/uso-diario/historial-y-autocompletado"
            },
            {
              label: "Explorador, visor y diff",
              slug: "docs/uso-diario/explorador-visor-y-diff"
            },
            {
              label: "Navegador integrado y puertos",
              slug: "docs/uso-diario/navegador-integrado"
            },
            {
              label: "Estadísticas y agentes de IA",
              slug: "docs/uso-diario/estadisticas-y-agentes-ia"
            },
            {
              label: "Sesiones, cierre seguro y notificaciones",
              slug: "docs/uso-diario/sesiones-cierre-y-notificaciones"
            }
          ]
        },
        {
          label: "Configuración",
          items: [
            {
              label: "Centro de configuración visual",
              slug: "docs/configuracion/centro-de-configuracion"
            },
            {
              label: "Referencia de config.json",
              slug: "docs/configuracion/config-json"
            },
            {
              label: "Perfiles de shell",
              slug: "docs/configuracion/perfiles-de-shell"
            },
            {
              label: "Integración de shell (OSC)",
              slug: "docs/configuracion/integracion-de-shell"
            },
            {
              label: "Temas y tokens visuales",
              slug: "docs/configuracion/temas"
            },
            {
              label: "Atajos de teclado y paleta",
              slug: "docs/configuracion/atajos-de-teclado"
            }
          ]
        },
        {
          label: "Portabilidad, migración y CLI",
          items: [
            {
              label: "Exportar e importar",
              slug: "docs/portabilidad/exportar-e-importar"
            },
            {
              label: "Guía de migración",
              slug: "docs/portabilidad/migracion"
            },
            {
              label: "CLI, variables y archivos",
              slug: "docs/portabilidad/cli-y-variables"
            }
          ]
        },
        {
          label: "Guías avanzadas",
          items: [
            {
              label: "Buenas prácticas",
              slug: "docs/avanzado/buenas-practicas"
            },
            {
              label: "Rendimiento y benchmarks",
              slug: "docs/avanzado/rendimiento-y-benchmarks"
            },
            {
              label: "Solución de problemas",
              slug: "docs/avanzado/solucion-de-problemas"
            }
          ]
        }
      ]
    })
  ],
  vite: {
    plugins: [tailwindcss()]
  }
})
