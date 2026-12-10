/*
 * A small line highlighter with xlr8's `ui.syntax` tokens (the Vercel Docs
 * Geist palette of xlr8 Dark and xlr8 Light, v0.20.0).
 */

export interface SyntaxPalette {
  comment: string
  string: string
  number: string
  keyword: string
  fn: string
  type: string
  property: string
  punctuation: string
  heading: string
}

export const SYNTAX_DARK: SyntaxPalette = {
  comment: "#8f8f8f",
  string: "#62c073",
  number: "#52a8ff",
  keyword: "#f75f8f",
  fn: "#bf7af0",
  type: "#52a8ff",
  property: "#52a8ff",
  punctuation: "#a1a1a1",
  heading: "#52a8ff"
}

export const SYNTAX_LIGHT: SyntaxPalette = {
  comment: "#666666",
  string: "#067a6e",
  number: "#0068d6",
  keyword: "#d11a61",
  fn: "#7820bc",
  type: "#0068d6",
  property: "#0068d6",
  punctuation: "#666666",
  heading: "#0068d6"
}

const RUST_KW = new Set([
  "pub",
  "fn",
  "let",
  "mut",
  "impl",
  "struct",
  "enum",
  "use",
  "mod",
  "const",
  "self",
  "Self",
  "crate",
  "for",
  "in",
  "if",
  "else",
  "match",
  "return",
  "as",
  "true",
  "false"
])

type Tok = [string, keyof SyntaxPalette | null]

function rust(line: string): Tok[] {
  const out: Tok[] = []
  const comment = line.indexOf("//")
  const code = comment >= 0 ? line.slice(0, comment) : line
  const re =
    /("(?:[^"\\]|\\.)*")|(\b\d[\d_.]*(?:f32|u64|usize)?\b)|(\b[A-Za-z_]\w*\b)|(\s+)|([^\w\s"]+)/g
  let m: RegExpExecArray | null
  while ((m = re.exec(code))) {
    const [tok, str, num, word] = m
    if (str) out.push([tok, "string"])
    else if (num) out.push([tok, "number"])
    else if (word) {
      const next = code.slice(re.lastIndex).trimStart()
      if (RUST_KW.has(word)) out.push([tok, "keyword"])
      else if (/^[A-Z]/.test(word)) out.push([tok, "type"])
      else if (next.startsWith("(") || next.startsWith("!"))
        out.push([tok, "fn"])
      else out.push([tok, null])
    } else if (m[5]) out.push([tok, "punctuation"])
    else out.push([tok, null])
  }
  if (comment >= 0) out.push([line.slice(comment), "comment"])
  return out
}

function toml(line: string): Tok[] {
  const t = line.trim()
  if (t.startsWith("#")) return [[line, "comment"]]
  if (t.startsWith("[")) return [[line, "heading"]]
  const m = /^(\s*)([\w.-]+)(\s*=\s*)(.*)$/.exec(line)
  if (!m) return [[line, null]]
  const value = m[4]
  const kind = value.startsWith('"')
    ? "string"
    : /^\d/.test(value)
      ? "number"
      : "keyword"
  return [
    [m[1], null],
    [m[2], "property"],
    [m[3], "punctuation"],
    [value, kind]
  ]
}

function json(line: string): Tok[] {
  const out: Tok[] = []
  const re =
    /("(?:[^"\\]|\\.)*")(\s*:)?|(\b\d+(?:\.\d+)?\b)|(\btrue\b|\bfalse\b|\bnull\b)|([{}[\],])|(\s+|.)/g
  let m: RegExpExecArray | null
  while ((m = re.exec(line))) {
    if (m[1]) {
      out.push([m[1], m[2] ? "property" : "string"])
      if (m[2]) out.push([m[2], "punctuation"])
    } else if (m[3]) out.push([m[3], "number"])
    else if (m[4]) out.push([m[4], "keyword"])
    else if (m[5]) out.push([m[5], "punctuation"])
    else out.push([m[0], null])
  }
  return out
}

function markdown(line: string): Tok[] {
  if (line.startsWith("#")) return [[line, "heading"]]
  if (line.startsWith("- "))
    return [
      ["- ", "punctuation"],
      [line.slice(2), null]
    ]
  return [[line, null]]
}

export function highlight(path: string, line: string): Tok[] {
  const ext = path.slice(path.lastIndexOf(".") + 1).toLowerCase()
  if (ext === "rs") return rust(line)
  if (ext === "toml") return toml(line)
  if (ext === "json") return json(line)
  if (ext === "md") return markdown(line)
  return [[line, null]]
}

export function HighlightedLine({
  path,
  text,
  palette,
  fg
}: {
  path: string
  text: string
  palette: SyntaxPalette
  fg: string
}) {
  return (
    <>
      {highlight(path, text).map(([tok, kind], i) => (
        <span
          key={i}
          style={{ color: kind ? palette[kind] : fg }}
        >
          {tok}
        </span>
      ))}
    </>
  )
}
