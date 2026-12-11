import type { Locale } from "@/libs/i18n"

const MONTHS_EN = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec"
] as const

const MONTHS_ES = [
  "ene",
  "feb",
  "mar",
  "abr",
  "may",
  "jun",
  "jul",
  "ago",
  "sep",
  "oct",
  "nov",
  "dic"
] as const

export function formatReleaseDate(
  isoDate: string,
  locale: Locale = "en"
): string {
  const parts = isoDate.split("-").map(Number)
  if (parts.length !== 3 || parts.some(Number.isNaN)) {
    return isoDate
  }
  const [year, month, day] = parts
  const months = locale === "es" ? MONTHS_ES : MONTHS_EN
  const monthName = months[month - 1]
  if (!monthName) return isoDate
  return locale === "es"
    ? `${day} ${monthName} ${year}`
    : `${monthName} ${day}, ${year}`
}

export function estimateReadingMinutes(markdownBody?: string): number {
  if (!markdownBody) return 1
  const plain = markdownBody
    .replace(/```[\s\S]*?```/g, " ")
    .replace(/`[^`]*`/g, " ")
    .replace(/[#*_>\-|[\]()]/g, " ")
    .trim()
  const words = plain ? plain.split(/\s+/).length : 0
  return Math.max(1, Math.ceil(words / 210))
}

export function getBlogSlug(id: string): string {
  return id.replace(/^(en|es)\//, "")
}
