import { glob } from "astro/loaders"
import { z } from "astro/zod"
import { docsLoader, i18nLoader } from "@astrojs/starlight/loaders"
import { docsSchema, i18nSchema } from "@astrojs/starlight/schema"
import { defineCollection } from "astro:content"

const docs = defineCollection({
  loader: docsLoader(),
  schema: docsSchema()
})

const i18n = defineCollection({
  loader: i18nLoader(),
  schema: i18nSchema()
})

const blog = defineCollection({
  loader: glob({ pattern: "**/*.md", base: "./src/content/blog" }),
  schema: z.object({
    version: z.string(),
    tag: z.string(),
    title: z.string(),
    summary: z.string(),
    date: z.string(),
    order: z.number(),
    category: z.enum([
      "UI",
      "Performance",
      "AI Agents",
      "Themes",
      "Core",
      "Rendimiento",
      "Agentes IA",
      "Temas"
    ]),
    tags: z.array(z.string()),
    compareUrl: z.url()
  })
})

export const collections = { docs, i18n, blog }
