/**
 * Theme tokens of the demo, copied from xlr8's own themes
 * (`assets/themes/xlr8-dark.json` and `xlr8-light.json`) so the demo
 * paints with the exact colors the app resolves at runtime.
 */
export interface DemoTokens {
  light: boolean
  background: string
  elevated: string
  border: string
  accent: string
  onAccent: string
  accentSoft: string
  fg: string
  muted: string
  success: string
  error: string
  warning: string
  chipBackground: string
  chipText: string
  ansi: {
    red: string
    green: string
    yellow: string
    blue: string
    magenta: string
    cyan: string
    white: string
    brightBlack: string
  }
}

export const DARK_TOKENS: DemoTokens = {
  light: false,
  background: "#000000",
  elevated: "#121212",
  border: "#262626",
  accent: "#519afd",
  onAccent: "#000000",
  accentSoft: "#1c1c1c",
  fg: "#ffffff",
  muted: "#ababab",
  success: "#3fb950",
  error: "#f85149",
  warning: "#d29922",
  chipBackground: "#121212",
  chipText: "#d4d4d4",
  ansi: {
    red: "#ff7b72",
    green: "#3fb950",
    yellow: "#d29922",
    blue: "#58a6ff",
    magenta: "#bc8cff",
    cyan: "#39c5cf",
    white: "#d4d4d4",
    brightBlack: "#737373"
  }
}

export const LIGHT_TOKENS: DemoTokens = {
  light: true,
  background: "#ffffff",
  elevated: "#ffffff",
  border: "#e0e0e0",
  accent: "#1d6ff2",
  onAccent: "#ffffff",
  accentSoft: "#ededed",
  fg: "#000000",
  muted: "#545454",
  success: "#1a7f37",
  error: "#cf222e",
  warning: "#9a6700",
  chipBackground: "#f5f5f5",
  chipText: "#2b2b2b",
  ansi: {
    red: "#cf222e",
    green: "#116329",
    yellow: "#4d2d00",
    blue: "#0969da",
    magenta: "#8250df",
    cyan: "#1b7c83",
    white: "#737373",
    brightBlack: "#525252"
  }
}

/** `hex` (`#rrggbb`) at opacity `a`, for state overlays and badge tints. */
export function withAlpha(hex: string, a: number): string {
  const n = Number.parseInt(hex.slice(1), 16)
  return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${a})`
}

/** xlr8's state opacities (`StateAlpha`): foreground over a surface. */
export const STATE_HOVER = 0.1
export const STATE_SELECTED = 0.14

/** Formats an elapsed time like xlr8's block headers (`12ms`, `1.4s`, `2m 05s`). */
export function formatDuration(ms: number): string {
  if (ms < 1000) return `${Math.round(ms)}ms`
  if (ms < 60_000) return `${(ms / 1000).toFixed(1)}s`
  const m = Math.floor(ms / 60_000)
  const s = Math.floor((ms % 60_000) / 1000)
  return `${m}m ${String(s).padStart(2, "0")}s`
}

export function nowHHMM(): string {
  const d = new Date()
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`
}
