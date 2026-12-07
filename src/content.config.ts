import { glob } from "astro/loaders"
import { z } from "astro/zod"
import { docsLoader } from "@astrojs/starlight/loaders"
import { docsSchema } from "@astrojs/starlight/schema"
import { defineCollection } from "astro:content"

const docs = defineCollection({
  loader: docsLoader(),
  schema: docsSchema()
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
    category: z.enum(["UI", "Rendimiento", "Agentes IA", "Temas", "Core"]),
    tags: z.array(z.string()),
    compareUrl: z.url()
  })
})

export const collections = { docs, blog }
