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

export function formatReleaseDate(isoDate: string): string {
  const parts = isoDate.split("-").map(Number)
  if (parts.length !== 3 || parts.some(Number.isNaN)) {
    return isoDate
  }
  const [year, month, day] = parts
  const monthName = MONTHS_ES[month - 1]
  if (!monthName) return isoDate
  return `${day} ${monthName} ${year}`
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
