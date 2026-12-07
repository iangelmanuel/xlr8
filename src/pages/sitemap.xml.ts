import type { APIRoute } from "astro"
import { getCollection } from "astro:content"
import { SITE } from "@/config/site"

interface SitemapEntry {
  path: string
  changeFrequency: "daily" | "weekly" | "monthly"
  priority: string
}

export const GET: APIRoute = async () => {
  const lastModified = new Date().toISOString()

  const docs = await getCollection("docs")
  const blogPosts = await getCollection("blog")

  const routes: SitemapEntry[] = [
    { path: "/", changeFrequency: "monthly", priority: "1.0" },
    { path: "/es", changeFrequency: "monthly", priority: "0.9" },
    { path: "/blog", changeFrequency: "weekly", priority: "0.8" },
    { path: "/es/blog", changeFrequency: "weekly", priority: "0.8" },
    ...docs.map((entry) => {
      const normalized = entry.id.replace(/\/index$/, "")
      return {
        path: `/${normalized}`,
        changeFrequency: "weekly" as const,
        priority:
          normalized === "docs" || normalized === "es/docs" ? "0.9" : "0.8"
      }
    }),
    ...blogPosts.map((post) => {
      const isEs = post.id.startsWith("es/")
      const slug = post.id.replace(/^(en|es)\//, "")
      return {
        path: isEs ? `/es/blog/${slug}` : `/blog/${slug}`,
        changeFrequency: "monthly" as const,
        priority: "0.7"
      }
    })
  ]

  const urls = routes
    .map(
      (route) => `  <url>
    <loc>${SITE.seo.url}${route.path}</loc>
    <lastmod>${lastModified}</lastmod>
    <changefreq>${route.changeFrequency}</changefreq>
    <priority>${route.priority}</priority>
  </url>`
    )
    .join("\n")

  const body = `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${urls}
</urlset>
`

  return new Response(body, {
    headers: { "Content-Type": "application/xml; charset=utf-8" }
  })
}
