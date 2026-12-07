import { useEffect, useMemo, useRef, useState } from "preact/hooks"
import {
  DEMO_DIFFS,
  DEMO_FILES,
  type DemoDiffFile,
  type DemoFile,
  KNOWN_COMMANDS
} from "@/features/landingpage/data/landing"
import { copyToClipboard } from "@/libs/clipboard"
import type { Locale } from "@/libs/i18n"

type SidePanel = "sessions" | "files" | "changes" | null
type MainView = "terminal" | "stats" | "file" | "diff" | "settings"
type DemoTheme = "dark" | "light"
type SessionMode = "shell" | "claude" | "nextjs" | "codex"
type ClaudePermissionMode = "accept edits on" | "plan mode on" | "default"

interface DemoTab {
  id: string
  title: string
  tool: "xlr8" | "claude" | "pnpm" | "codex" | "pwsh"
  mode: SessionMode
  shellName: string
  branch: string
  cwd: string
  gitAhead: number
  gitAdd: number
  gitDel: number
  activeDot?: boolean
}

interface BlockLine {
  text: string
  tone?: "muted" | "blue" | "green" | "red" | "yellow" | "cyan" | "strong"
}

interface CommandBlock {
  id: string
  command: string
  cwd: string
  branch: string
  time: string
  duration: string
  exitCode: number
  collapsed: boolean
  lines: BlockLine[]
}

interface ClaudeToolCall {
  name: "Read" | "Update" | "Bash" | "Search"
  target: string
  result: string
  diff?: Array<{ line: number; type: "ctx" | "add" | "del"; text: string }>
}

interface ClaudeTurn {
  id: string
  prompt: string
  tools: ClaudeToolCall[]
  reply: string
}

interface CodexTurn {
  id: string
  prompt: string
  explored: string
  ran?: { cmd: string; output: string }
  reply: string
}

interface NextLogLine {
  id: string
  kind: "compile" | "compiled" | "request" | "warn"
  text: string
  duration?: string
  status?: number
}

const INITIAL_TABS: DemoTab[] = [
  {
    id: "tab-1",
    title: "pnpm dev",
    tool: "pnpm",
    mode: "nextjs",
    shellName: "pnpm 12.18",
    branch: "main",
    cwd: "~/dev/xlr8-app",
    gitAhead: 0,
    gitAdd: 5,
    gitDel: 2,
    activeDot: true
  },
  {
    id: "tab-2",
    title: "Claude Code",
    tool: "claude",
    mode: "claude",
    shellName: "claude · TUI",
    branch: "feat/v0.16",
    cwd: "~/dev/xlr8",
    gitAhead: 2,
    gitAdd: 14,
    gitDel: 6,
    activeDot: true
  },
  {
    id: "tab-3",
    title: "Codex CLI",
    tool: "codex",
    mode: "codex",
    shellName: "codex · TUI",
    branch: "perf/atlas",
    cwd: "~/dev/xlr8",
    gitAhead: 1,
    gitAdd: 8,
    gitDel: 3,
    activeDot: true
  },
  {
    id: "tab-4",
    title: "xlr8",
    tool: "xlr8",
    mode: "shell",
    shellName: "PowerShell 7",
    branch: "main",
    cwd: "~/dev/xlr8",
    gitAhead: 1,
    gitAdd: 3,
    gitDel: 1
  }
]

const INITIAL_BLOCKS_BY_TAB: Record<string, CommandBlock[]> = {
  "tab-4": [
    {
      id: "blk-1",
      command: "xlr8 --bench",
      cwd: "~/dev/xlr8",
      branch: "main",
      time: "18:04",
      duration: "1.84 ms p99",
      exitCode: 0,
      collapsed: false,
      lines: [
        {
          text: "adapter  NVIDIA RTX 4050 · Vulkan · Mailbox · 165 Hz",
          tone: "muted"
        },
        {
          text: "frame    mean 1.15 ms  ·  p99 1.84 ms  ·  budget 6.06 ms",
          tone: "blue"
        },
        {
          text: "idle     0.0 ms CPU (10 s)  ·  release 13.8 MB (LTO + strip)",
          tone: "green"
        }
      ]
    },
    {
      id: "blk-2",
      command: "git status -sb",
      cwd: "~/dev/xlr8",
      branch: "main",
      time: "18:05",
      duration: "11 ms",
      exitCode: 0,
      collapsed: false,
      lines: [
        { text: "## main...origin/main [ahead 1]", tone: "strong" },
        { text: " M src/ui/design.rs", tone: "yellow" },
        { text: " M config.json", tone: "yellow" }
      ]
    }
  ]
}

function getInitialClaudeTurns(locale: Locale): ClaudeTurn[] {
  const es = locale === "es"
  return [
    {
      id: "ct-1",
      prompt: es
        ? "Evita el re-shaping en el atlas de glifos cuando hago scroll rápido."
        : "Avoid re-shaping in the glyph atlas during fast scrolling.",
      tools: [
        {
          name: "Read",
          target: "src/renderer/atlas.rs",
          result: "Read 142 lines (ctrl+o to expand)"
        },
        {
          name: "Update",
          target: "src/renderer/atlas.rs",
          result:
            "Updated src/renderer/atlas.rs with 2 additions and 1 removal",
          diff: [
            {
              line: 83,
              type: "ctx",
              text: "pub fn shape_visible_row(&mut self, row_idx: usize) {"
            },
            {
              line: 84,
              type: "del",
              text: "    let glyph = self.shaper.shape_row(row_idx, self.font_size);"
            },
            {
              line: 84,
              type: "add",
              text: "    let key = self.row_hash(row_idx, self.font_size);"
            },
            {
              line: 85,
              type: "add",
              text: "    let glyph = self.cache.get_or_insert_with(key, || self.shaper.shape_row(row_idx));"
            }
          ]
        },
        {
          name: "Bash",
          target: "cargo test --release",
          result: "test result: ok. 148 passed; 0 failed; finished in 1.41s"
        }
      ],
      reply: es
        ? "Cacheé el shaping por hash de fila en GlyphAtlas. En el benchmark de 100 MB el p99 bajó de 2.41 ms a 1.84 ms sin alojar memoria por frame."
        : "Cached row shaping by row hash in GlyphAtlas. On the 100 MB benchmark, p99 dropped from 2.41 ms to 1.84 ms with zero per-frame allocations."
    }
  ]
}

const INITIAL_NEXT_LOGS: NextLogLine[] = [
  { id: "nx-1", kind: "compile", text: "Compiling / ..." },
  { id: "nx-2", kind: "compiled", text: "Compiled / in 428ms" },
  {
    id: "nx-3",
    kind: "request",
    text: "GET /",
    status: 200,
    duration: "482ms"
  },
  {
    id: "nx-4",
    kind: "request",
    text: "GET /api/metrics",
    status: 200,
    duration: "14ms"
  },
  { id: "nx-5", kind: "compiled", text: "Compiled /docs in 94ms" },
  {
    id: "nx-6",
    kind: "request",
    text: "GET /docs",
    status: 200,
    duration: "118ms"
  }
]

function getInitialCodexTurns(locale: Locale): CodexTurn[] {
  const es = locale === "es"
  return [
    {
      id: "cx-1",
      prompt: es
        ? "Audita el lock de Term durante el snapshot incremental."
        : "Audit the Term lock during incremental snapshots.",
      explored: "Explored 1 file, 2 searches",
      ran: {
        cmd: "xlr8 --bench session",
        output:
          "snapshot_100_lines: 2.53ms  ·  max_term_lock: 1.81ms  ·  p99: 2.55ms"
      },
      reply: es
        ? "El búfer reutilizado en src/session/store.rs mantiene el lock de Term en 1.81 ms (< 2 ms meta) guardando 10 pestañas con 5,000 líneas cada una."
        : "The reused buffer in src/session/store.rs keeps the Term lock at 1.81 ms (< 2 ms target) while saving 10 tabs with 5,000 lines each."
    }
  ]
}

const HEATMAP_WEEKS = [
  [0, 1, 2, 1, 3, 2, 0],
  [1, 2, 3, 2, 4, 1, 0],
  [0, 1, 1, 3, 2, 2, 1],
  [2, 3, 4, 2, 3, 1, 0],
  [1, 2, 2, 4, 3, 2, 1],
  [0, 3, 4, 4, 2, 1, 0],
  [1, 2, 3, 3, 4, 3, 1],
  [2, 4, 3, 2, 4, 2, 0],
  [1, 1, 2, 3, 2, 1, 0],
  [2, 3, 4, 4, 3, 2, 1],
  [1, 2, 3, 2, 4, 3, 0],
  [3, 4, 4, 3, 4, 2, 1],
  [2, 3, 2, 4, 3, 1, 0],
  [1, 2, 4, 3, 4, 2, 1]
]

function nowHHMM(): string {
  const d = new Date()
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`
}

/* Exact Lucide icons from xlr8/src/ui/icons.rs */
function LucideIcon({
  name,
  size = 16
}: {
  name:
    | "square-terminal"
    | "list-tree"
    | "git-compare"
    | "chart-column"
    | "globe"
    | "settings"
    | "panel-left"
    | "panel-right"
    | "pip"
    | "plus"
    | "close"
    | "search"
    | "git-branch"
    | "folder"
  size?: number
}) {
  const common = {
    width: size,
    height: size,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    "stroke-width": "1.85",
    "stroke-linecap": "round" as const,
    "stroke-linejoin": "round" as const,
    "aria-hidden": "true" as const
  }

  switch (name) {
    case "square-terminal":
      return (
        <svg {...common}>
          <path d="m7 11 2-2-2-2" />
          <path d="M11 13h4" />
          <rect
            width="18"
            height="18"
            x="3"
            y="3"
            rx="2"
          />
        </svg>
      )
    case "list-tree":
      return (
        <svg {...common}>
          <path d="M21 12h-8" />
          <path d="M21 6H8" />
          <path d="M21 18h-8" />
          <path d="M3 6v4c0 1.1.9 2 2 2h3" />
          <path d="M3 10v6c0 1.1.9 2 2 2h3" />
        </svg>
      )
    case "git-compare":
      return (
        <svg {...common}>
          <circle
            cx="18"
            cy="18"
            r="3"
          />
          <circle
            cx="6"
            cy="6"
            r="3"
          />
          <path d="M13 6h3a2 2 0 0 1 2 2v7" />
          <path d="M11 18H8a2 2 0 0 1-2-2V9" />
        </svg>
      )
    case "chart-column":
      return (
        <svg {...common}>
          <path d="M3 3v16a2 2 0 0 0 2 2h16" />
          <path d="M18 17V9" />
          <path d="M13 17V5" />
          <path d="M8 17v-3" />
        </svg>
      )
    case "globe":
      return (
        <svg {...common}>
          <circle
            cx="12"
            cy="12"
            r="10"
          />
          <path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20" />
          <path d="M2 12h20" />
        </svg>
      )
    case "settings":
      return (
        <svg {...common}>
          <path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z" />
          <circle
            cx="12"
            cy="12"
            r="3"
          />
        </svg>
      )
    case "panel-left":
      return (
        <svg {...common}>
          <rect
            width="18"
            height="18"
            x="3"
            y="3"
            rx="2"
          />
          <path d="M9 3v18" />
        </svg>
      )
    case "panel-right":
      return (
        <svg {...common}>
          <rect
            width="18"
            height="18"
            x="3"
            y="3"
            rx="2"
          />
          <path d="M15 3v18" />
        </svg>
      )
    case "pip":
      return (
        <svg {...common}>
          <path d="M21 9V6a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v10c0 1.1.9 2 2 2h4" />
          <rect
            width="10"
            height="7"
            x="12"
            y="13"
            rx="2"
          />
        </svg>
      )
    case "plus":
      return (
        <svg {...common}>
          <path d="M5 12h14" />
          <path d="M12 5v14" />
        </svg>
      )
    case "close":
      return (
        <svg {...common}>
          <path d="M18 6 6 18" />
          <path d="m6 6 12 12" />
        </svg>
      )
    case "search":
      return (
        <svg {...common}>
          <circle
            cx="11"
            cy="11"
            r="8"
          />
          <path d="m21 21-4.3-4.3" />
        </svg>
      )
    case "git-branch":
      return (
        <svg {...common}>
          <line
            x1="6"
            x2="6"
            y1="3"
            y2="15"
          />
          <circle
            cx="18"
            cy="6"
            r="3"
          />
          <circle
            cx="6"
            cy="18"
            r="3"
          />
          <path d="M18 9a9 9 0 0 1-9 9" />
        </svg>
      )
    case "folder":
      return (
        <svg {...common}>
          <path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" />
        </svg>
      )
  }
}

/* Official brand marks for real session providers */
function ToolBrandIcon({
  tool,
  size = 18
}: {
  tool: DemoTab["tool"]
  size?: number
}) {
  if (tool === "xlr8") {
    return (
      <svg
        width={size}
        height={size}
        viewBox="0 0 1024 1024"
        aria-hidden="true"
      >
        <rect
          x="20"
          y="20"
          width="984"
          height="984"
          rx="220"
          fill="#0a0a0a"
          stroke="#262626"
          stroke-width="32"
        />
        <rect
          x="216.8"
          y="290.6"
          width="98.4"
          height="49.2"
          fill="#519AFD"
        />
        <rect
          x="216.8"
          y="339.8"
          width="147.6"
          height="49.2"
          fill="#519AFD"
        />
        <rect
          x="266"
          y="389"
          width="147.6"
          height="49.2"
          fill="#519AFD"
        />
        <rect
          x="315.2"
          y="438.2"
          width="147.6"
          height="49.2"
          fill="#519AFD"
        />
        <rect
          x="364.4"
          y="487.4"
          width="147.6"
          height="49.2"
          fill="#519AFD"
        />
        <rect
          x="315.2"
          y="536.6"
          width="147.6"
          height="49.2"
          fill="#519AFD"
        />
        <rect
          x="266"
          y="585.8"
          width="147.6"
          height="49.2"
          fill="#519AFD"
        />
        <rect
          x="216.8"
          y="635"
          width="147.6"
          height="49.2"
          fill="#519AFD"
        />
        <rect
          x="216.8"
          y="684.2"
          width="98.4"
          height="49.2"
          fill="#519AFD"
        />
        <rect
          x="548.9"
          y="635"
          width="258.3"
          height="55.35"
          fill="#E0E0E3"
        />
      </svg>
    )
  }

  if (tool === "claude") {
    return (
      <svg
        width={size}
        height={size}
        viewBox="0 0 24 24"
        fill="#D97757"
        aria-hidden="true"
      >
        <path d="M16.98 3.23a.82.82 0 0 0-1.1.33l-3.22 6.08L9.6 3.55a.82.82 0 0 0-1.46.74l2.9 5.77-5.8-2.88a.82.82 0 0 0-.74 1.46l6.08 3.04-6.08 3.04a.82.82 0 1 0 .74 1.46l5.8-2.9-2.9 5.8a.82.82 0 1 0 1.46.74l3.06-6.09 3.22 6.08a.82.82 0 1 0 1.45-.77l-3.04-5.73 5.75 2.88a.82.82 0 0 0 .74-1.46l-6.09-3.04 6.09-3.04a.82.82 0 0 0-.74-1.46l-5.75 2.88 3.04-5.74a.82.82 0 0 0-.35-1.1Z" />
      </svg>
    )
  }

  if (tool === "pnpm") {
    return (
      <svg
        width={size}
        height={size}
        viewBox="0 0 24 24"
        aria-hidden="true"
      >
        <rect
          x="2"
          y="2"
          width="5.8"
          height="5.8"
          rx="0.6"
          fill="#F69220"
        />
        <rect
          x="9.1"
          y="2"
          width="5.8"
          height="5.8"
          rx="0.6"
          fill="#F69220"
        />
        <rect
          x="16.2"
          y="2"
          width="5.8"
          height="5.8"
          rx="0.6"
          fill="#F69220"
        />
        <rect
          x="16.2"
          y="9.1"
          width="5.8"
          height="5.8"
          rx="0.6"
          fill="#F69220"
        />
        <rect
          x="9.1"
          y="9.1"
          width="5.8"
          height="5.8"
          rx="0.6"
          fill="#9CA3AF"
        />
        <rect
          x="9.1"
          y="16.2"
          width="5.8"
          height="5.8"
          rx="0.6"
          fill="#9CA3AF"
        />
        <rect
          x="16.2"
          y="16.2"
          width="5.8"
          height="5.8"
          rx="0.6"
          fill="#9CA3AF"
        />
        <rect
          x="2"
          y="16.2"
          width="5.8"
          height="5.8"
          rx="0.6"
          fill="#9CA3AF"
        />
      </svg>
    )
  }

  if (tool === "codex") {
    return (
      <svg
        width={size}
        height={size}
        viewBox="0 0 24 24"
        fill="currentColor"
        aria-hidden="true"
      >
        <path d="M22.28 9.82a5.98 5.98 0 0 0-.52-4.91 6.05 6.05 0 0 0-6.51-2.9A6.07 6.07 0 0 0 4.98 4.18a5.98 5.98 0 0 0-4 2.9 6.05 6.05 0 0 0 .74 7.1 5.98 5.98 0 0 0 .51 4.91 6.05 6.05 0 0 0 6.51 2.9 5.98 5.98 0 0 0 4.5 2.01 6.06 6.06 0 0 0 5.77-4.2 5.99 5.99 0 0 0 4-2.9 6.06 6.06 0 0 0-.73-7.08Zm-9.02 12.6a4.48 4.48 0 0 1-2.88-1.04l.14-.08 4.78-2.76a.8.8 0 0 0 .39-.68v-6.74l2.02 1.17a.07.07 0 0 1 .04.05v5.58a4.5 4.5 0 0 1-4.49 4.5Zm-9.66-4.12a4.47 4.47 0 0 1-.54-3.01l.15.08 4.78 2.76a.77.77 0 0 0 .78 0l5.84-3.37v2.33a.08.08 0 0 1-.03.06L9.74 19.95a4.5 4.5 0 0 1-6.14-1.65ZM2.34 7.9a4.49 4.49 0 0 1 2.37-1.97V11.6a.77.77 0 0 0 .39.68l5.81 3.35-2.02 1.17a.08.08 0 0 1-.07 0L4.04 14.04A4.5 4.5 0 0 1 2.34 7.9Zm16.6 3.86-5.83-3.39 2.02-1.16a.08.08 0 0 1 .07 0l4.83 2.79a4.49 4.49 0 0 1-.68 8.1v-5.67a.79.79 0 0 0-.4-.67Zm2.01-3.02-.14-.09-4.77-2.78a.78.78 0 0 0-.79 0L9.41 9.23V6.9a.07.07 0 0 1 .03-.06l4.83-2.79a4.5 4.5 0 0 1 6.68 4.66ZM8.31 12.86l-2.02-1.16a.08.08 0 0 1-.04-.06V6.07a4.5 4.5 0 0 1 7.38-3.45l-.14.08-4.78 2.76a.8.8 0 0 0-.39.68l-.01 6.72Zm1.1-2.36 2.6-1.5 2.6 1.5v3l-2.6 1.5-2.6-1.5v-3Z" />
      </svg>
    )
  }

  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      aria-hidden="true"
    >
      <path
        d="M4.6 4h16.2c.9 0 1.5.8 1.3 1.7l-2.6 12.6c-.2.8-.9 1.4-1.7 1.4H3.2c-.9 0-1.5-.8-1.3-1.7L4.6 4Z"
        fill="#2671BE"
      />
      <path
        d="m7.8 8.2 4.3 3.7-5.1 3.7"
        fill="none"
        stroke="#ffffff"
        stroke-width="1.9"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <line
        x1="12.6"
        y1="15.5"
        x2="16.4"
        y2="15.5"
        stroke="#ffffff"
        stroke-width="1.9"
        stroke-linecap="round"
      />
    </svg>
  )
}

function runDemoCommand(
  raw: string,
  cwd: string,
  branch: string,
  locale: Locale
): {
  clear?: boolean
  openStats?: boolean
  openBrowser?: boolean
  openFile?: string
  openDiff?: boolean
  switchToMode?: SessionMode
  block?: CommandBlock
} {
  const cmd = raw.trim()
  const lower = cmd.toLowerCase()
  const base = {
    id: `blk-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
    command: cmd,
    cwd,
    branch,
    time: nowHHMM(),
    collapsed: false
  }

  if (lower === "clear" || lower === "cls") return { clear: true }
  if (lower === "stats") return { openStats: true }
  if (lower === "browser") return { openBrowser: true }
  if (lower === "git diff") return { openDiff: true }
  if (lower === "cat config.json") return { openFile: "config.json" }
  if (lower === "cat cargo.toml") return { openFile: "Cargo.toml" }
  if (lower === "claude") return { switchToMode: "claude" }
  if (lower === "pnpm dev") return { switchToMode: "nextjs" }
  if (lower === "codex") return { switchToMode: "codex" }

  if (lower === "help") {
    const es = locale === "es"
    return {
      block: {
        ...base,
        duration: "1 ms",
        exitCode: 0,
        lines: [
          {
            text: es
              ? "xlr8 --bench          Renderizado GPU, p99 y CPU en reposo"
              : "xlr8 --bench          GPU rendering, p99 & idle CPU",
            tone: "blue"
          },
          {
            text: es
              ? "xlr8 --bench typing   Latencia tecla-a-píxel del editor"
              : "xlr8 --bench typing   Editor key-to-pixel latency",
            tone: "blue"
          },
          {
            text: es
              ? "git status / git diff Estado git y visor de diffs"
              : "git status / git diff Git status and diff viewer",
            tone: "blue"
          },
          {
            text: es
              ? "cat config.json / ls  Abre el visor con resaltado"
              : "cat config.json / ls  Open syntax-highlighted viewer",
            tone: "blue"
          },
          {
            text: es
              ? "claude / codex / pnpm dev  Abre cada sesión interactiva"
              : "claude / codex / pnpm dev  Open each interactive session",
            tone: "cyan"
          },
          {
            text: es
              ? "stats / browser       Abre Stats o el navegador localhost"
              : "stats / browser       Open Stats or localhost browser",
            tone: "muted"
          }
        ]
      }
    }
  }

  if (lower === "xlr8 --bench") {
    return {
      block: {
        ...base,
        duration: "1.84 ms p99",
        exitCode: 0,
        lines: [
          {
            text: "adapter  NVIDIA RTX 4050 · Vulkan · Mailbox · 165 Hz",
            tone: "muted"
          },
          {
            text: "frame    mean 1.15 ms  ·  p99 1.84 ms  ·  budget 6.06 ms",
            tone: "blue"
          },
          {
            text: "idle     0.0 ms CPU (10 s)  ·  release 13.8 MB (LTO + strip)",
            tone: "green"
          }
        ]
      }
    }
  }

  if (lower === "xlr8 --bench typing") {
    const es = locale === "es"
    return {
      block: {
        ...base,
        duration: "1.99 ms mean",
        exitCode: 0,
        lines: [
          {
            text: es
              ? "editor integrado   mean 1.99 ms  ·  p99 4.01 ms"
              : "integrated editor  mean 1.99 ms  ·  p99 4.01 ms",
            tone: "green"
          },
          {
            text: es
              ? "modo clásico PTY   mean 10.93 ms ·  p99 12.94 ms (ConPTY)"
              : "classic PTY mode   mean 10.93 ms ·  p99 12.94 ms (ConPTY)",
            tone: "muted"
          },
          {
            text: "config startup     0.48 ms       ·  hot-reload 35 ms",
            tone: "blue"
          }
        ]
      }
    }
  }

  if (lower === "git status" || lower === "git status -sb") {
    return {
      block: {
        ...base,
        duration: "11 ms",
        exitCode: 0,
        lines: [
          { text: "## main...origin/main [ahead 1]", tone: "strong" },
          { text: " M src/ui/design.rs  (+2 -1)", tone: "yellow" },
          { text: " M config.json       (+1 -0)", tone: "yellow" }
        ]
      }
    }
  }

  if (lower === "ls" || lower === "dir") {
    return {
      block: {
        ...base,
        duration: "2 ms",
        exitCode: 0,
        lines: [
          {
            text: "Cargo.toml   config.json   src/ui/design.rs   src/renderer/atlas.rs",
            tone: "blue"
          }
        ]
      }
    }
  }

  if (lower === "stack" || lower === "about") {
    return {
      block: {
        ...base,
        duration: "1 ms",
        exitCode: 0,
        lines: [
          {
            text: "xlr8 v0.16.0 · Rust 2024 · wgpu 25 · winit 0.30 · alacritty_terminal",
            tone: "blue"
          },
          {
            text: "cosmic-text · swash · etagere · portable-pty · syntect · wry",
            tone: "muted"
          }
        ]
      }
    }
  }

  const es = locale === "es"
  return {
    block: {
      ...base,
      duration: "2 ms",
      exitCode: 127,
      lines: [
        {
          text: es
            ? `demo: comando no reconocido '${cmd}'`
            : `demo: unrecognized command '${cmd}'`,
          tone: "red"
        },
        {
          text: es
            ? "Prueba: help, xlr8 --bench, git status, claude, codex, pnpm dev"
            : "Try: help, xlr8 --bench, git status, claude, codex, pnpm dev",
          tone: "muted"
        }
      ]
    }
  }
}

export default function TerminalDemo({ locale = "en" }: { locale?: Locale }) {
  const es = locale === "es"
  /* Window chrome states */
  const [windowClosed, setWindowClosed] = useState<boolean>(false)
  const [windowMinimized, setWindowMinimized] = useState<boolean>(false)
  const [windowExpanded, setWindowExpanded] = useState<boolean>(false)

  /* Resizable sidebar & browser widths */
  const [sideWidth, setSideWidth] = useState<number>(248)
  const [browserWidth, setBrowserWidth] = useState<number>(280)
  const [resizingSide, setResizingSide] = useState<boolean>(false)
  const [resizingBrowser, setResizingBrowser] = useState<boolean>(false)

  /* Tabs & panels */
  const [tabs, setTabs] = useState<DemoTab[]>(INITIAL_TABS)
  const [activeTabId, setActiveTabId] = useState<string>("tab-1")
  const [sidePanel, setSidePanel] = useState<SidePanel>("sessions")
  const [sidePosition, setSidePosition] = useState<"left" | "right">("left")
  const [sessionFilter, setSessionFilter] = useState<string>("")
  const [mainView, setMainView] = useState<MainView>("terminal")
  const [browserOpen, setBrowserOpen] = useState<boolean>(false)
  const [browserMobile, setBrowserMobile] = useState<boolean>(false)
  const [browserReloadCount, setBrowserReloadCount] = useState<number>(0)
  const [demoTheme, setDemoTheme] = useState<DemoTheme>("dark")

  /* Per-session interactive state */
  const [blocksByTab, setBlocksByTab] = useState<
    Record<string, CommandBlock[]>
  >(INITIAL_BLOCKS_BY_TAB)
  const [claudeTurns, setClaudeTurns] = useState<ClaudeTurn[]>(() =>
    getInitialClaudeTurns(locale)
  )
  const [claudePermMode, setClaudePermMode] =
    useState<ClaudePermissionMode>("accept edits on")
  const [codexTurns, setCodexTurns] = useState<CodexTurn[]>(() =>
    getInitialCodexTurns(locale)
  )
  const [nextLogs, setNextLogs] = useState<NextLogLine[]>(INITIAL_NEXT_LOGS)
  const [nextRunning, setNextRunning] = useState<boolean>(true)
  const [claudeInput, setClaudeInput] = useState<string>("")
  const [codexInput, setCodexInput] = useState<string>("")

  const [selectedFile, setSelectedFile] = useState<DemoFile>(DEMO_FILES[1])
  const [selectedDiff, setSelectedDiff] = useState<DemoDiffFile>(DEMO_DIFFS[0])

  const [input, setInput] = useState<string>("")
  const [history, setHistory] = useState<string[]>([
    "xlr8 --bench",
    "git status -sb"
  ])
  const [historyIdx, setHistoryIdx] = useState<number>(-1)
  const [copiedId, setCopiedId] = useState<string | null>(null)
  const [hoveredHeat, setHoveredHeat] = useState<string | null>(null)

  const scrollRef = useRef<HTMLDivElement>(null)
  const dragStartX = useRef<number>(0)
  const dragStartWidth = useRef<number>(248)

  const activeTab = useMemo(
    () => tabs.find((t) => t.id === activeTabId) ?? tabs[0] ?? null,
    [tabs, activeTabId]
  )

  const activeBlocks = useMemo(
    () => (activeTab ? (blocksByTab[activeTab.id] ?? []) : []),
    [blocksByTab, activeTab]
  )

  const filteredTabs = useMemo(() => {
    const q = sessionFilter.trim().toLowerCase()
    if (!q) return tabs
    return tabs.filter(
      (t) =>
        t.title.toLowerCase().includes(q) ||
        t.branch.toLowerCase().includes(q) ||
        t.cwd.toLowerCase().includes(q)
    )
  }, [tabs, sessionFilter])

  const ghostSuggestion = useMemo(() => {
    const trimmed = input.trimStart()
    if (!trimmed || trimmed.includes("\n")) return ""
    const match = KNOWN_COMMANDS.find(
      (c) =>
        c.toLowerCase().startsWith(trimmed.toLowerCase()) &&
        c.length > trimmed.length
    )
    return match ? match.slice(trimmed.length) : ""
  }, [input])

  /* Drag-resize listeners for sidebar */
  useEffect(() => {
    if (!resizingSide) return
    const onMove = (e: PointerEvent) => {
      const delta =
        sidePosition === "left"
          ? e.clientX - dragStartX.current
          : dragStartX.current - e.clientX
      const next = Math.max(180, Math.min(400, dragStartWidth.current + delta))
      setSideWidth(next)
    }
    const onUp = () => setResizingSide(false)
    window.addEventListener("pointermove", onMove)
    window.addEventListener("pointerup", onUp)
    return () => {
      window.removeEventListener("pointermove", onMove)
      window.removeEventListener("pointerup", onUp)
    }
  }, [resizingSide, sidePosition])

  /* Drag-resize listeners for docked browser */
  useEffect(() => {
    if (!resizingBrowser) return
    const onMove = (e: PointerEvent) => {
      const delta = dragStartX.current - e.clientX
      const next = Math.max(220, Math.min(440, dragStartWidth.current + delta))
      setBrowserWidth(next)
    }
    const onUp = () => setResizingBrowser(false)
    window.addEventListener("pointermove", onMove)
    window.addEventListener("pointerup", onUp)
    return () => {
      window.removeEventListener("pointermove", onMove)
      window.removeEventListener("pointerup", onUp)
    }
  }, [resizingBrowser])

  useEffect(() => {
    if (mainView === "terminal" && scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight
    }
  }, [activeBlocks, claudeTurns, codexTurns, nextLogs, activeTabId, mainView])

  const closeTab = (id: string) => {
    setTabs((prev) => {
      const idx = prev.findIndex((t) => t.id === id)
      const next = prev.filter((t) => t.id !== id)
      if (id === activeTabId) {
        const fallback = next[Math.max(0, idx - 1)] ?? next[0] ?? null
        setActiveTabId(fallback ? fallback.id : "")
      }
      return next
    })
  }

  const addNewTab = () => {
    if (tabs.length >= 6) return
    const id = `tab-${Date.now()}`
    const next: DemoTab = {
      id,
      title: `PowerShell ${tabs.length + 1}`,
      tool: "pwsh",
      mode: "shell",
      shellName: "PowerShell 7",
      branch: "main",
      cwd: "~/dev/xlr8",
      gitAhead: 0,
      gitAdd: 0,
      gitDel: 0
    }
    setTabs((prev) => [...prev, next])
    setBlocksByTab((prev) => ({ ...prev, [id]: [] }))
    setActiveTabId(id)
    setMainView("terminal")
  }

  const executeCommand = (cmdText: string) => {
    if (!activeTab) return
    const clean = cmdText.trim()
    if (!clean) return
    setHistory((prev) =>
      [clean, ...prev.filter((i) => i !== clean)].slice(0, 20)
    )
    setHistoryIdx(-1)
    setInput("")

    const result = runDemoCommand(
      clean,
      activeTab.cwd,
      activeTab.branch,
      locale
    )
    if (result.switchToMode) {
      const target = tabs.find((t) => t.mode === result.switchToMode)
      if (target) {
        setActiveTabId(target.id)
        setMainView("terminal")
        return
      }
    }
    if (result.clear) {
      setBlocksByTab((prev) => ({ ...prev, [activeTab.id]: [] }))
      setMainView("terminal")
      return
    }
    if (result.openStats) {
      setMainView("stats")
      return
    }
    if (result.openBrowser) {
      setBrowserOpen(true)
      setMainView("terminal")
      return
    }
    if (result.openFile) {
      const found = DEMO_FILES.find((f) => f.path === result.openFile)
      if (found) {
        setSelectedFile(found)
        setSidePanel("files")
        setMainView("file")
      }
      return
    }
    if (result.openDiff) {
      setSidePanel("changes")
      setMainView("diff")
      return
    }
    if (result.block) {
      setBlocksByTab((prev) => ({
        ...prev,
        [activeTab.id]: [...(prev[activeTab.id] ?? []), result.block!]
      }))
      setMainView("terminal")
    }
  }

  const submitClaudePrompt = (raw: string) => {
    const prompt = raw.trim()
    if (!prompt) return
    setClaudeInput("")
    setClaudeTurns((prev) => [
      ...prev,
      {
        id: `ct-${Date.now()}`,
        prompt,
        tools: [
          {
            name: "Read",
            target: "src/ui/design.rs",
            result: "Read 96 lines (ctrl+o to expand)"
          },
          {
            name: "Bash",
            target: "cargo check",
            result: "Finished `dev` profile [unoptimized + debuginfo] in 0.62s"
          }
        ],
        reply: es
          ? "Listo. Los tokens y el layout pasan cargo check y mantienen 0.0 ms de CPU en reposo."
          : "Done. Tokens and layout pass cargo check and keep idle CPU at 0.0 ms."
      }
    ])
  }

  const submitCodexPrompt = (raw: string) => {
    const prompt = raw.trim()
    if (!prompt) return
    setCodexInput("")
    setCodexTurns((prev) => [
      ...prev,
      {
        id: `cx-${Date.now()}`,
        prompt,
        explored: "Explored 2 files",
        ran: {
          cmd: "xlr8 --bench typing",
          output: "editor_mean: 1.99ms  ·  editor_p99: 4.01ms  ·  165Hz OK"
        },
        reply: es
          ? "Confirmado en perfil release: la latencia tecla-a-píxel se mantiene dentro de un único frame a 165 Hz."
          : "Confirmed in release profile: key-to-pixel latency stays within a single 165 Hz frame."
      }
    ])
  }

  const triggerNextFastRefresh = () => {
    if (!nextRunning) return
    setBrowserReloadCount((c) => c + 1)
    setNextLogs((prev) => [
      ...prev,
      {
        id: `nx-${Date.now()}-a`,
        kind: "compiled",
        text: "Compiled / in 38ms (Fast Refresh)"
      },
      {
        id: `nx-${Date.now()}-b`,
        kind: "request",
        text: "GET /",
        status: 200,
        duration: "44ms"
      }
    ])
  }

  const toggleNextServer = () => {
    if (nextRunning) {
      setNextRunning(false)
      setNextLogs((prev) => [
        ...prev,
        {
          id: `nx-${Date.now()}-stop`,
          kind: "warn",
          text: "^C  SIGINT received — Next.js dev server stopped cleanly"
        }
      ])
    } else {
      setNextRunning(true)
      setNextLogs((prev) => [
        ...prev,
        {
          id: `nx-${Date.now()}-start`,
          kind: "compiled",
          text: "Ready in 284ms (Turbopack)"
        }
      ])
    }
  }

  const cycleClaudePermMode = () => {
    setClaudePermMode((prev) =>
      prev === "accept edits on"
        ? "plan mode on"
        : prev === "plan mode on"
          ? "default"
          : "accept edits on"
    )
  }

  const handleKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault()
      executeCommand(input)
      return
    }
    if ((e.key === "Tab" || e.key === "ArrowRight") && ghostSuggestion) {
      const target = e.currentTarget as HTMLTextAreaElement
      if (e.key === "Tab" || target.selectionStart === input.length) {
        e.preventDefault()
        setInput(input + ghostSuggestion)
      }
      return
    }
    if (e.key === "ArrowUp" && !input.includes("\n")) {
      if (history.length === 0) return
      e.preventDefault()
      const nextIdx = Math.min(historyIdx + 1, history.length - 1)
      setHistoryIdx(nextIdx)
      setInput(history[nextIdx])
      return
    }
    if (e.key === "ArrowDown" && !input.includes("\n")) {
      if (historyIdx <= 0) {
        setHistoryIdx(-1)
        setInput("")
      } else {
        e.preventDefault()
        const nextIdx = historyIdx - 1
        setHistoryIdx(nextIdx)
        setInput(history[nextIdx])
      }
    }
  }

  const handleCopy = async (id: string, text: string) => {
    await copyToClipboard(text)
    setCopiedId(id)
    window.setTimeout(() => {
      setCopiedId((cur) => (cur === id ? null : cur))
    }, 1300)
  }

  const isLight = demoTheme === "light"
  const bgWin = isLight
    ? "bg-[#ffffff] text-[#171717]"
    : "bg-[#000000] text-[#ffffff]"
  const borderCls = isLight ? "border-[#e5e5e5]" : "border-[#262626]"
  const activeRowCls = isLight ? "bg-[#f0f0f0]" : "bg-[#1c1c1c]"
  const hoverRowCls = isLight ? "hover:bg-[#f5f5f5]" : "hover:bg-[#121212]"
  const mutedCls = isLight ? "text-[#525252]" : "text-[#ababab]"
  const dimCls = isLight ? "text-[#737373]" : "text-[#737373]"

  /* Closed window state (when clicking red macOS close button) */
  if (windowClosed) {
    return (
      <div class="flex h-[320px] flex-col items-center justify-center rounded-[12px] border border-xlr8-border bg-[#0a0a0a] p-6 text-center">
        <div class="flex h-12 w-12 items-center justify-center rounded-xl border border-xlr8-border bg-black">
          <ToolBrandIcon
            tool="xlr8"
            size={28}
          />
        </div>
        <div class="mt-4 font-pixel text-lg text-xlr8-blue">
          {es ? "Sesión guardada en 2.53 ms" : "Session saved in 2.53 ms"}
        </div>
        <p class="mt-1.5 font-mono text-xs text-xlr8-muted">
          {es
            ? `Tus ${tabs.length} pestañas y bloques quedaron persistidos en disco.`
            : `Your ${tabs.length} tabs and blocks were persisted to disk.`}
        </p>
        <button
          type="button"
          onClick={() => {
            setWindowClosed(false)
            setWindowMinimized(false)
          }}
          class="mt-5 inline-flex items-center gap-2 rounded-[6px] bg-xlr8-blue px-4 py-2 text-xs font-semibold text-black transition-colors hover:bg-xlr8-accent-hover"
        >
          {es ? "Reabrir xlr8" : "Reopen xlr8"}
        </button>
      </div>
    )
  }

  const sidePanelIcon =
    sidePanel === "sessions"
      ? "square-terminal"
      : sidePanel === "files"
        ? "list-tree"
        : "git-compare"

  const sidePanelTitle =
    sidePanel === "sessions"
      ? "Sessions"
      : sidePanel === "files"
        ? "Files"
        : "Changes"

  const sideResizeHandle = (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={es ? "Redimensionar panel lateral" : "Resize side panel"}
      onPointerDown={(e) => {
        e.preventDefault()
        dragStartX.current = e.clientX
        dragStartWidth.current = sideWidth
        setResizingSide(true)
      }}
      class={`hidden w-1.5 shrink-0 cursor-col-resize transition-colors sm:block ${
        resizingSide ? "bg-[#519afd]" : "bg-transparent hover:bg-[#519afd]/70"
      }`}
    />
  )

  const sidePanelNode = sidePanel ? (
    <>
      {sidePosition === "right" && sideResizeHandle}
      <aside
        aria-label={es ? "Panel lateral de xlr8" : "xlr8 side panel"}
        style={{ "--side-w": `${sideWidth}px` } as Record<string, string>}
        class={`flex w-full shrink-0 flex-col sm:w-[var(--side-w)] ${bgWin} ${
          sidePosition === "left"
            ? `border-b sm:border-r sm:border-b-0 ${borderCls}`
            : `border-t sm:border-t-0 sm:border-l ${borderCls}`
        }`}
      >
        {/* Sidebar header */}
        <div class="flex h-10 items-center justify-between gap-1 px-2.5 pt-1">
          <div class="flex min-w-0 items-center gap-2">
            <span class={mutedCls}>
              <LucideIcon
                name={sidePanelIcon}
                size={14}
              />
            </span>
            <span class="truncate text-[13px] font-semibold">
              {sidePanelTitle}
            </span>
            {sidePanel === "changes" && (
              <span
                class={`rounded-full px-1.5 py-0.5 font-mono text-[10px] ${activeRowCls}`}
              >
                2
              </span>
            )}
          </div>

          <div class="flex items-center gap-0.5">
            {sidePanel === "sessions" ? (
              <button
                type="button"
                onClick={addNewTab}
                title="New Tab"
                aria-label="New Tab"
                class={`flex h-7 w-7 items-center justify-center rounded-[6px] transition-colors hover:text-[#519afd] ${mutedCls}`}
              >
                <LucideIcon
                  name="plus"
                  size={16}
                />
              </button>
            ) : (
              <span
                title="Float Files and Changes"
                class={`flex h-7 w-7 items-center justify-center rounded-[6px] ${dimCls}`}
              >
                <LucideIcon
                  name="pip"
                  size={14}
                />
              </span>
            )}

            <button
              type="button"
              onClick={() =>
                setSidePosition((p) => (p === "left" ? "right" : "left"))
              }
              title={
                sidePosition === "left"
                  ? "Move to the right"
                  : "Move to the left"
              }
              aria-label="Move panel side"
              class={`flex h-7 w-7 items-center justify-center rounded-[6px] transition-colors hover:text-[#519afd] ${mutedCls}`}
            >
              <LucideIcon
                name={sidePosition === "left" ? "panel-right" : "panel-left"}
                size={14}
              />
            </button>

            <button
              type="button"
              onClick={() => setSidePanel(null)}
              title={`Close ${sidePanelTitle}`}
              aria-label={`Close ${sidePanelTitle}`}
              class={`flex h-7 w-7 items-center justify-center rounded-[6px] transition-colors hover:text-[#519afd] ${mutedCls}`}
            >
              <LucideIcon
                name="close"
                size={14}
              />
            </button>
          </div>
        </div>

        {/* Search field */}
        <div class="px-2.5 pt-1.5 pb-2">
          <div
            class={`flex h-8 items-center gap-2 rounded-[6px] border px-2.5 ${bgWin} ${borderCls}`}
          >
            <span class={dimCls}>
              <LucideIcon
                name="search"
                size={13}
              />
            </span>
            <input
              type="text"
              value={sessionFilter}
              onInput={(e) =>
                setSessionFilter((e.currentTarget as HTMLInputElement).value)
              }
              placeholder={
                sidePanel === "sessions"
                  ? "Filter sessions..."
                  : sidePanel === "files"
                    ? "Filter files..."
                    : "Filter changes..."
              }
              aria-label="Filtrar panel"
              class="w-full bg-transparent text-xs outline-none placeholder:text-[#737373]"
            />
          </div>
        </div>

        {/* Panel List */}
        <div class="flex-1 overflow-y-auto px-1.5 pb-2">
          {sidePanel === "sessions" && (
            <div class="space-y-0.5">
              {filteredTabs.map((tab) => {
                const active = activeTab?.id === tab.id
                return (
                  <div
                    key={tab.id}
                    class={`group relative flex h-[54px] w-full items-center gap-2.5 rounded-[6px] px-2.5 transition-colors ${
                      active ? activeRowCls : hoverRowCls
                    }`}
                  >
                    <button
                      type="button"
                      onClick={() => {
                        setActiveTabId(tab.id)
                        setMainView("terminal")
                      }}
                      class="flex min-w-0 flex-1 items-center gap-2.5 text-left"
                    >
                      <div class="flex h-7 w-7 shrink-0 items-center justify-center">
                        <ToolBrandIcon
                          tool={tab.tool}
                          size={18}
                        />
                      </div>
                      <div class="min-w-0 flex-1">
                        <div
                          class={`truncate text-[13px] leading-tight ${
                            active ? "font-semibold" : "font-medium opacity-85"
                          }`}
                        >
                          {tab.title}
                        </div>
                        <div
                          class={`mt-0.5 flex items-center gap-1 truncate font-mono text-[11px] ${mutedCls}`}
                        >
                          <LucideIcon
                            name="git-branch"
                            size={11}
                          />
                          <span class="truncate">{tab.branch}</span>
                        </div>
                      </div>
                    </button>

                    <div class="flex shrink-0 items-center gap-1">
                      {tab.activeDot && (
                        <span
                          class={`h-1.5 w-1.5 rounded-full group-hover:hidden ${
                            tab.mode === "nextjs"
                              ? nextRunning
                                ? "bg-[#3fb950]"
                                : "bg-[#737373]"
                              : "bg-[#519afd]"
                          }`}
                          aria-hidden="true"
                        />
                      )}
                      <button
                        type="button"
                        onClick={() => closeTab(tab.id)}
                        title={`Cerrar ${tab.title}`}
                        aria-label={`Cerrar sesión ${tab.title}`}
                        class={`hidden h-5 w-5 items-center justify-center rounded transition-colors group-hover:flex hover:bg-[#262626] hover:text-white focus:flex ${mutedCls}`}
                      >
                        <LucideIcon
                          name="close"
                          size={12}
                        />
                      </button>
                    </div>
                  </div>
                )
              })}
            </div>
          )}

          {sidePanel === "files" && (
            <div class="space-y-0.5">
              {DEMO_FILES.map((file) => {
                const open =
                  mainView === "file" && selectedFile.path === file.path
                return (
                  <button
                    key={file.path}
                    type="button"
                    onClick={() => {
                      setSelectedFile(file)
                      setMainView("file")
                    }}
                    class={`flex h-8 w-full items-center justify-between rounded-[6px] px-2.5 text-left font-mono text-xs transition-colors ${
                      open ? activeRowCls : hoverRowCls
                    }`}
                  >
                    <span class="truncate">{file.path}</span>
                    {file.gitStatus && (
                      <span class="ml-2 text-[10px] font-semibold text-[#d29922]">
                        {file.gitStatus}
                      </span>
                    )}
                  </button>
                )
              })}
            </div>
          )}

          {sidePanel === "changes" && (
            <div class="space-y-0.5">
              {DEMO_DIFFS.map((diff) => {
                const open =
                  mainView === "diff" && selectedDiff.path === diff.path
                return (
                  <button
                    key={diff.path}
                    type="button"
                    onClick={() => {
                      setSelectedDiff(diff)
                      setMainView("diff")
                    }}
                    class={`flex h-8 w-full items-center justify-between rounded-[6px] px-2.5 text-left font-mono text-xs transition-colors ${
                      open ? activeRowCls : hoverRowCls
                    }`}
                  >
                    <span class="truncate">{diff.path}</span>
                    <span class="ml-2 shrink-0 text-[11px] tabular-nums">
                      <span class="text-[#3fb950]">+{diff.added}</span>{" "}
                      <span class="text-[#f85149]">−{diff.removed}</span>
                    </span>
                  </button>
                )
              })}
            </div>
          )}
        </div>
      </aside>
      {sidePosition === "left" && sideResizeHandle}
    </>
  ) : null

  return (
    <div
      class={`overflow-hidden rounded-[12px] border shadow-[0_24px_80px_rgba(0,0,0,0.85)] transition-colors duration-200 ${
        resizingSide || resizingBrowser ? "select-none" : ""
      } ${borderCls} ${bgWin}`}
    >
      {/* 42px Titlebar with interactive macOS traffic lights on the left */}
      <div
        class={`flex h-[42px] items-center justify-between gap-2 border-b px-3 ${borderCls}`}
      >
        {/* Left: Interactive macOS traffic lights + active session title or horizontal tabs */}
        <div class="flex min-w-0 items-center gap-3">
          <div class="group/lights flex shrink-0 items-center gap-2">
            <button
              type="button"
              onClick={() => setWindowClosed(true)}
              title={es ? "Cerrar ventana" : "Close window"}
              aria-label={es ? "Cerrar ventana" : "Close window"}
              class="flex h-3 w-3 items-center justify-center rounded-full bg-[#ff5f57] text-[9px] leading-none font-bold text-black/0 ring-1 ring-black/20 transition-colors ring-inset group-hover/lights:text-black/75"
            >
              ×
            </button>
            <button
              type="button"
              onClick={() => setWindowMinimized((m) => !m)}
              title={
                windowMinimized
                  ? es
                    ? "Restaurar ventana"
                    : "Restore window"
                  : es
                    ? "Minimizar"
                    : "Minimize"
              }
              aria-label={
                windowMinimized
                  ? es
                    ? "Restaurar ventana"
                    : "Restore window"
                  : es
                    ? "Minimizar"
                    : "Minimize"
              }
              class="flex h-3 w-3 items-center justify-center rounded-full bg-[#febc2e] text-[9px] leading-none font-bold text-black/0 ring-1 ring-black/20 transition-colors ring-inset group-hover/lights:text-black/75"
            >
              −
            </button>
            <button
              type="button"
              onClick={() => {
                setWindowMinimized(false)
                setWindowExpanded((ex) => !ex)
              }}
              title={
                windowExpanded
                  ? es
                    ? "Tamaño normal"
                    : "Normal size"
                  : es
                    ? "Expandir ventana"
                    : "Expand window"
              }
              aria-label={
                windowExpanded
                  ? es
                    ? "Tamaño normal"
                    : "Normal size"
                  : es
                    ? "Expandir ventana"
                    : "Expand window"
              }
              class="flex h-3 w-3 items-center justify-center rounded-full bg-[#28c840] text-[9px] leading-none font-bold text-black/0 ring-1 ring-black/20 transition-colors ring-inset group-hover/lights:text-black/75"
            >
              +
            </button>
          </div>

          <span
            class={`h-4 w-px shrink-0 ${isLight ? "bg-[#e5e5e5]" : "bg-[#262626]"}`}
            aria-hidden="true"
          />

          {sidePanel === "sessions" ? (
            activeTab ? (
              <div class="flex min-w-0 items-center gap-2">
                <ToolBrandIcon
                  tool={activeTab.tool}
                  size={16}
                />
                <span class="truncate text-[13px] font-medium">
                  {activeTab.title}
                </span>
                <span
                  class={`hidden font-mono text-[11px] sm:inline ${dimCls}`}
                >
                  — {activeTab.cwd}
                </span>
              </div>
            ) : (
              <span class={`text-xs ${mutedCls}`}>
                {es ? "Sin sesiones abiertas" : "No open sessions"}
              </span>
            )
          ) : (
            <div class="flex items-center gap-1 overflow-x-auto">
              {tabs.map((tab) => {
                const active = activeTab?.id === tab.id
                return (
                  <div
                    key={tab.id}
                    class={`group relative flex h-7 items-center gap-1 rounded-[6px] pr-1 pl-2 text-xs font-medium transition-colors ${
                      active ? activeRowCls : mutedCls
                    }`}
                  >
                    <button
                      type="button"
                      onClick={() => {
                        setActiveTabId(tab.id)
                        setMainView("terminal")
                      }}
                      class="flex items-center gap-1.5"
                    >
                      <ToolBrandIcon
                        tool={tab.tool}
                        size={14}
                      />
                      <span class="max-w-24 truncate">{tab.title}</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => closeTab(tab.id)}
                      aria-label={
                        es ? `Cerrar ${tab.title}` : `Close ${tab.title}`
                      }
                      class="flex h-4 w-4 items-center justify-center rounded opacity-60 transition-opacity hover:bg-[#262626] hover:text-white hover:opacity-100"
                    >
                      <LucideIcon
                        name="close"
                        size={11}
                      />
                    </button>
                    {active && (
                      <span class="absolute right-2 bottom-0 left-2 h-[2px] rounded-full bg-[#519afd]" />
                    )}
                  </div>
                )
              })}
              <button
                type="button"
                onClick={addNewTab}
                title="New Tab"
                aria-label="New Tab"
                class={`flex h-7 w-7 items-center justify-center rounded-[6px] transition-colors hover:text-[#519afd] ${mutedCls}`}
              >
                <LucideIcon
                  name="plus"
                  size={16}
                />
              </button>
            </div>
          )}
        </div>

        {/* Right: Exact v0.16 Lucide Icons */}
        <div class="flex shrink-0 items-center gap-1">
          <button
            type="button"
            onClick={() =>
              setSidePanel((s) => (s === "sessions" ? null : "sessions"))
            }
            title="Sessions (Ctrl+B)"
            aria-label="Sessions"
            aria-pressed={sidePanel === "sessions"}
            class={`flex h-7 w-7 items-center justify-center rounded-[6px] transition-colors ${
              sidePanel === "sessions"
                ? `${activeRowCls} text-[#519afd]`
                : `${mutedCls} hover:text-[#519afd]`
            }`}
          >
            <LucideIcon
              name="square-terminal"
              size={16}
            />
          </button>

          <button
            type="button"
            onClick={() =>
              setSidePanel((s) => (s === "files" ? null : "files"))
            }
            title="Files (Ctrl+Shift+E)"
            aria-label="Files"
            aria-pressed={sidePanel === "files"}
            class={`flex h-7 w-7 items-center justify-center rounded-[6px] transition-colors ${
              sidePanel === "files"
                ? `${activeRowCls} text-[#519afd]`
                : `${mutedCls} hover:text-[#519afd]`
            }`}
          >
            <LucideIcon
              name="list-tree"
              size={16}
            />
          </button>

          <button
            type="button"
            onClick={() =>
              setSidePanel((s) => (s === "changes" ? null : "changes"))
            }
            title="Changes (Ctrl+Shift+G)"
            aria-label="Changes"
            aria-pressed={sidePanel === "changes"}
            class={`relative flex h-7 w-7 items-center justify-center rounded-[6px] transition-colors ${
              sidePanel === "changes"
                ? `${activeRowCls} text-[#519afd]`
                : `${mutedCls} hover:text-[#519afd]`
            }`}
          >
            <LucideIcon
              name="git-compare"
              size={16}
            />
            <span class="absolute -top-0.5 -right-0.5 flex h-3.5 min-w-3.5 items-center justify-center rounded-full bg-[#519afd] px-1 font-mono text-[9px] font-bold text-black">
              2
            </span>
          </button>

          <button
            type="button"
            onClick={() =>
              setMainView((v) => (v === "stats" ? "terminal" : "stats"))
            }
            title="Stats"
            aria-label="Stats"
            aria-pressed={mainView === "stats"}
            class={`flex h-7 w-7 items-center justify-center rounded-[6px] transition-colors ${
              mainView === "stats"
                ? `${activeRowCls} text-[#519afd]`
                : `${mutedCls} hover:text-[#519afd]`
            }`}
          >
            <LucideIcon
              name="chart-column"
              size={16}
            />
          </button>

          <button
            type="button"
            onClick={() => setBrowserOpen((o) => !o)}
            title="Browser (Ctrl+Shift+B)"
            aria-label="Browser"
            aria-pressed={browserOpen}
            class={`relative flex h-7 w-7 items-center justify-center rounded-[6px] transition-colors ${
              browserOpen
                ? `${activeRowCls} text-[#519afd]`
                : `${mutedCls} hover:text-[#519afd]`
            }`}
          >
            <LucideIcon
              name="globe"
              size={16}
            />
            <span class="absolute -top-0.5 -right-0.5 flex h-3.5 min-w-3.5 items-center justify-center rounded-full bg-[#519afd] px-1 font-mono text-[9px] font-bold text-black">
              1
            </span>
          </button>

          <span
            class={`mx-1 h-4 w-px ${isLight ? "bg-[#e5e5e5]" : "bg-[#262626]"}`}
            aria-hidden="true"
          />

          <button
            type="button"
            onClick={() =>
              setMainView((v) => (v === "settings" ? "terminal" : "settings"))
            }
            title="Settings (Ctrl+,)"
            aria-label="Settings"
            aria-pressed={mainView === "settings"}
            class={`flex h-7 w-7 items-center justify-center rounded-[6px] transition-colors ${
              mainView === "settings"
                ? `${activeRowCls} text-[#519afd]`
                : `${mutedCls} hover:text-[#519afd]`
            }`}
          >
            <LucideIcon
              name="settings"
              size={16}
            />
          </button>
        </div>
      </div>

      {/* Main Split Workspace (collapses when minimized) */}
      {!windowMinimized && (
        <div
          class={`flex flex-col sm:flex-row ${
            windowExpanded
              ? "min-h-[600px] sm:h-[740px] lg:h-[780px]"
              : "min-h-[540px] sm:h-[640px] lg:h-[680px]"
          }`}
        >
          {sidePosition === "left" && sidePanelNode}

          {/* Center Terminal / View Canvas */}
          <div class={`flex min-w-0 flex-1 flex-col ${bgWin}`}>
            {/* Empty state if user closed all sessions */}
            {mainView === "terminal" && !activeTab && (
              <div class="flex flex-1 flex-col items-center justify-center p-6 text-center">
                <p class={`font-mono text-xs ${mutedCls}`}>
                  {es
                    ? "Todas las sesiones fueron cerradas."
                    : "All sessions were closed."}
                </p>
                <div class="mt-4 flex flex-wrap justify-center gap-2">
                  <button
                    type="button"
                    onClick={addNewTab}
                    class="rounded-[6px] bg-[#519afd] px-3.5 py-1.5 text-xs font-semibold text-black transition-colors hover:bg-[#6aa9fe]"
                  >
                    {es ? "+ Nueva pestaña" : "+ New tab"}
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setTabs(INITIAL_TABS)
                      setActiveTabId(INITIAL_TABS[0].id)
                    }}
                    class={`rounded-[6px] border px-3.5 py-1.5 text-xs transition-colors hover:border-[#519afd] hover:text-[#519afd] ${borderCls} ${mutedCls}`}
                  >
                    {es ? "Restaurar sesiones demo" : "Restore demo sessions"}
                  </button>
                </div>
              </div>
            )}

            {/* 1. AUTHENTIC CLAUDE CODE TUI */}
            {mainView === "terminal" && activeTab?.mode === "claude" && (
              <div class="flex flex-1 flex-col overflow-hidden font-mono text-[12.5px]">
                <div
                  ref={scrollRef}
                  class="flex-1 space-y-5 overflow-y-auto px-6 py-5"
                >
                  {/* Real Claude Code terminal welcome box with Clawd mascot */}
                  <div class="rounded-[6px] border border-[#D97757]/55 px-4 py-3">
                    <div class="-mt-5 mb-2 flex items-center gap-2">
                      <span
                        class={`px-1.5 text-[11.5px] font-semibold text-[#D97757] ${bgWin}`}
                      >
                        Claude Code v2.1.42
                      </span>
                    </div>
                    <div class="grid gap-4 sm:grid-cols-12">
                      <div class="flex items-center gap-4 sm:col-span-6 sm:border-r sm:border-[#262626] sm:pr-4">
                        <pre
                          aria-hidden="true"
                          class="leading-[1.15] text-[#D97757] select-none"
                        >{` ▐▛███▜▌\n▝▜█████▛▘\n  ▘▘ ▝▝`}</pre>
                        <div class="min-w-0 space-y-0.5 text-[11.5px]">
                          <div class="font-semibold">Welcome back!</div>
                          <div class={mutedCls}>Opus 4.6 · Claude Max</div>
                          <div class={`truncate ${dimCls}`}>
                            {activeTab.cwd}
                          </div>
                        </div>
                      </div>
                      <div class="space-y-1 text-[11.5px] sm:col-span-6">
                        <div class="font-semibold text-[#D97757]">
                          Tips for getting started
                        </div>
                        <div class={mutedCls}>
                          Run /init to create a CLAUDE.md file
                        </div>
                        <div class={dimCls}>
                          Shift+Enter for newline · /compact to summarize
                        </div>
                      </div>
                    </div>
                  </div>

                  {/* Real Claude Code conversation stream (❯ prompt, ⏺ tool, ⎿ output) */}
                  {claudeTurns.map((turn) => (
                    <div
                      key={turn.id}
                      class="space-y-3"
                    >
                      <div
                        class={`flex items-start gap-2 rounded-[4px] px-2.5 py-1.5 ${
                          isLight ? "bg-[#f5f5f5]" : "bg-[#141414]"
                        }`}
                      >
                        <span class={mutedCls}>❯</span>
                        <span>{turn.prompt}</span>
                      </div>

                      <div class="space-y-2.5">
                        {turn.tools.map((t, i) => (
                          <div
                            key={i}
                            class="space-y-1"
                          >
                            <div class="flex flex-wrap items-baseline gap-1.5">
                              <span class="text-[#3fb950]">⏺</span>
                              <span class="font-semibold">{t.name}</span>
                              <span class={mutedCls}>({t.target})</span>
                            </div>
                            <div class={`pl-4 text-[12px] ${dimCls}`}>
                              ⎿&nbsp;&nbsp;{t.result}
                            </div>
                            {t.diff && (
                              <div class="ml-7 overflow-x-auto pt-0.5 text-[11.5px] leading-relaxed">
                                {t.diff.map((d, di) => (
                                  <div
                                    key={di}
                                    class={`flex gap-2 px-1.5 ${
                                      d.type === "add"
                                        ? "bg-[#3fb950]/12 text-[#3fb950]"
                                        : d.type === "del"
                                          ? "bg-[#f85149]/12 text-[#f85149]"
                                          : dimCls
                                    }`}
                                  >
                                    <span class="w-6 shrink-0 text-right tabular-nums opacity-70 select-none">
                                      {d.line}
                                    </span>
                                    <span class="w-3 shrink-0 select-none">
                                      {d.type === "add"
                                        ? "+"
                                        : d.type === "del"
                                          ? "-"
                                          : " "}
                                    </span>
                                    <span class="whitespace-pre">{d.text}</span>
                                  </div>
                                ))}
                              </div>
                            )}
                          </div>
                        ))}

                        <div class="flex items-start gap-2 pt-1 leading-relaxed">
                          <span class={mutedCls}>⏺</span>
                          <span>{turn.reply}</span>
                        </div>
                      </div>
                    </div>
                  ))}
                </div>

                {/* Authentic Claude Code bottom rule-framed input */}
                <div class="px-6 pb-2">
                  <div class={`border-y py-2.5 ${borderCls}`}>
                    <div class="flex items-center gap-2.5 text-[13px]">
                      <span class="font-semibold text-[#D97757] select-none">
                        ❯
                      </span>
                      <input
                        type="text"
                        value={claudeInput}
                        onInput={(e) =>
                          setClaudeInput(
                            (e.currentTarget as HTMLInputElement).value
                          )
                        }
                        onKeyDown={(e) => {
                          if (e.key === "Enter") {
                            e.preventDefault()
                            submitClaudePrompt(claudeInput)
                          }
                        }}
                        placeholder='Try "refactor atlas.rs"'
                        aria-label="Prompt de Claude Code"
                        class="w-full bg-transparent outline-none placeholder:text-[#737373]"
                      />
                    </div>
                  </div>
                  <div
                    class={`mt-1.5 flex flex-wrap items-center justify-between gap-2 text-[11px] ${dimCls}`}
                  >
                    <button
                      type="button"
                      onClick={cycleClaudePermMode}
                      class="text-[#bc8cff] transition-opacity hover:opacity-80"
                    >
                      ⏵⏵ {claudePermMode} (shift+tab to cycle)
                    </button>
                    <span class="tabular-nums">Context: 18% · $0.14</span>
                  </div>
                </div>
              </div>
            )}

            {/* 2. AUTHENTIC NEXT.JS (TURBOPACK) DEV SERVER IN PNPM */}
            {mainView === "terminal" && activeTab?.mode === "nextjs" && (
              <div class="flex flex-1 flex-col overflow-hidden font-mono text-[12.5px]">
                <div
                  ref={scrollRef}
                  class="flex-1 space-y-3 overflow-y-auto px-6 py-5"
                >
                  {/* xlr8 running block header */}
                  <div class="flex flex-wrap items-center justify-between gap-2">
                    <div
                      class={`flex flex-wrap items-center gap-2 text-[11px] ${mutedCls}`}
                    >
                      <span>{activeTab.cwd}</span>
                      <span>·</span>
                      <span>{activeTab.branch}</span>
                      <span>·</span>
                      <span
                        class={`inline-flex items-center gap-1.5 rounded px-1.5 py-0.5 text-[10px] font-semibold ${
                          nextRunning
                            ? "bg-[#3fb950]/15 text-[#3fb950]"
                            : "bg-[#737373]/20 text-[#ababab]"
                        }`}
                      >
                        <span
                          class={`h-1.5 w-1.5 rounded-full ${
                            nextRunning ? "bg-[#3fb950]" : "bg-[#737373]"
                          }`}
                        />
                        {nextRunning ? "running" : "stopped"}
                      </span>
                    </div>

                    <div class="flex items-center gap-1.5">
                      {nextRunning && (
                        <button
                          type="button"
                          onClick={triggerNextFastRefresh}
                          class={`rounded-[6px] border px-2 py-0.5 text-[11px] transition-colors hover:border-[#519afd] hover:text-[#519afd] ${borderCls} ${mutedCls}`}
                        >
                          Fast Refresh
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={toggleNextServer}
                        class={`rounded-[6px] border px-2 py-0.5 text-[11px] transition-colors hover:border-[#519afd] hover:text-[#519afd] ${borderCls} ${mutedCls}`}
                      >
                        {nextRunning ? "Ctrl+C" : "Reiniciar"}
                      </button>
                    </div>
                  </div>

                  {/* Exact pnpm + Next.js Turbopack output */}
                  <div class="space-y-0.5 leading-relaxed">
                    <div class="font-medium">pnpm dev</div>
                    <div class={`pt-2 ${mutedCls}`}>
                      &gt; xlr8-app@0.16.0 dev {activeTab.cwd}
                    </div>
                    <div class={mutedCls}>&gt; next dev --turbopack</div>

                    <div class="pt-3 pl-2">
                      <div class="font-semibold">
                        <span class="text-[#bc8cff]">▲ Next.js 15.3.2</span>{" "}
                        <span class={mutedCls}>(Turbopack)</span>
                      </div>
                      <div class="pl-1">
                        <span class={mutedCls}>
                          -
                          Local:&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;
                        </span>
                        <button
                          type="button"
                          onClick={() => setBrowserOpen(true)}
                          class="text-[#519afd] underline decoration-[#519afd]/50 underline-offset-4 hover:text-[#6aa9fe]"
                        >
                          http://localhost:3000
                        </button>
                      </div>
                      <div class={`pl-1 ${mutedCls}`}>
                        -
                        Network:&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;http://192.168.1.42:3000
                      </div>
                      <div class={`pl-1 ${mutedCls}`}>
                        - Experiments (use with caution):
                      </div>
                      <div class={`pl-4 ${dimCls}`}>· reactCompiler</div>
                    </div>

                    <div class="space-y-0.5 pt-3">
                      <div>
                        <span class="text-[#3fb950]">✓</span>{" "}
                        <span class={mutedCls}>Starting...</span>
                      </div>
                      <div>
                        <span class="text-[#3fb950]">✓</span> Ready in 312ms
                      </div>
                      {nextLogs.map((entry) => (
                        <div key={entry.id}>
                          {entry.kind === "compile" && (
                            <span class={mutedCls}>
                              <span class="text-[#ffffff]">○</span> {entry.text}
                            </span>
                          )}
                          {entry.kind === "compiled" && (
                            <span>
                              <span class="text-[#3fb950]">✓</span> {entry.text}
                            </span>
                          )}
                          {entry.kind === "request" && (
                            <span class="tabular-nums">
                              {" "}
                              {entry.text}{" "}
                              <span class="text-[#3fb950]">{entry.status}</span>{" "}
                              <span class={dimCls}>in {entry.duration}</span>
                            </span>
                          )}
                          {entry.kind === "warn" && (
                            <span class="text-[#d29922]">{entry.text}</span>
                          )}
                        </div>
                      ))}
                    </div>
                  </div>
                </div>
              </div>
            )}

            {/* 3. AUTHENTIC OPENAI CODEX CLI TUI */}
            {mainView === "terminal" && activeTab?.mode === "codex" && (
              <div class="flex flex-1 flex-col overflow-hidden font-mono text-[12.5px]">
                <div
                  ref={scrollRef}
                  class="flex-1 space-y-5 overflow-y-auto px-6 py-5"
                >
                  {/* Real Codex CLI rounded header box */}
                  <div
                    class={`max-w-lg rounded-[6px] border px-4 py-3 text-[12px] leading-relaxed ${borderCls}`}
                  >
                    <div class="font-semibold">
                      &gt;_ OpenAI Codex{" "}
                      <span class={`font-normal ${dimCls}`}>(v0.48.0)</span>
                    </div>
                    <div class="mt-2 grid grid-cols-[88px_1fr] gap-y-0.5">
                      <span class={dimCls}>model:</span>
                      <span>
                        gpt-5.3-codex high{" "}
                        <span class={dimCls}>/model to change</span>
                      </span>
                      <span class={dimCls}>directory:</span>
                      <span>{activeTab.cwd}</span>
                    </div>
                  </div>

                  {/* Codex conversation stream */}
                  {codexTurns.map((turn) => (
                    <div
                      key={turn.id}
                      class="space-y-2.5"
                    >
                      <div
                        class={`flex items-start gap-2 rounded-[4px] px-2.5 py-1.5 ${
                          isLight ? "bg-[#f5f5f5]" : "bg-[#141414]"
                        }`}
                      >
                        <span class={dimCls}>›</span>
                        <span>{turn.prompt}</span>
                      </div>

                      <div class={`text-[12px] italic ${dimCls}`}>
                        • {turn.explored}
                      </div>

                      {turn.ran && (
                        <div class="space-y-1 text-[12px]">
                          <div>
                            <span class="text-[#3fb950]">•</span>{" "}
                            <span class="font-semibold">Ran</span>{" "}
                            <span class={mutedCls}>{turn.ran.cmd}</span>
                          </div>
                          <div class={`pl-3 ${dimCls}`}>
                            └ {turn.ran.output}
                          </div>
                        </div>
                      )}

                      <div class="leading-relaxed">• {turn.reply}</div>
                    </div>
                  ))}
                </div>

                {/* Authentic Codex CLI prompt box + footer */}
                <div class="px-6 pb-2">
                  <div
                    class={`rounded-[6px] border px-3 py-2.5 ${bgWin} ${borderCls}`}
                  >
                    <div class="flex items-center gap-2 text-[13px]">
                      <span class={dimCls}>›</span>
                      <input
                        type="text"
                        value={codexInput}
                        onInput={(e) =>
                          setCodexInput(
                            (e.currentTarget as HTMLInputElement).value
                          )
                        }
                        onKeyDown={(e) => {
                          if (e.key === "Enter") {
                            e.preventDefault()
                            submitCodexPrompt(codexInput)
                          }
                        }}
                        placeholder="Ask Codex to do anything"
                        aria-label="Prompt de Codex CLI"
                        class="w-full bg-transparent outline-none placeholder:text-[#737373]"
                      />
                    </div>
                  </div>
                  <div
                    class={`mt-1.5 flex flex-wrap items-center justify-between gap-2 text-[11px] ${dimCls}`}
                  >
                    <span>gpt-5.3-codex high · 91% context left</span>
                    <span>
                      {activeTab.cwd} ({activeTab.branch}) · ? for shortcuts
                    </span>
                  </div>
                </div>
              </div>
            )}

            {/* 4. XLR8 NATIVE SHELL SESSION */}
            {mainView === "terminal" && activeTab?.mode === "shell" && (
              <>
                <div
                  ref={scrollRef}
                  class="flex-1 space-y-5 overflow-y-auto px-6 py-5"
                >
                  {activeBlocks.length === 0 ? (
                    <div class="flex h-full items-center justify-center">
                      <p class={`font-mono text-xs ${mutedCls}`}>
                        {es
                          ? "Sesión lista · escribe "
                          : "Session ready · type "}
                        <span class="text-[#519afd]">help</span>{" "}
                        {es ? "o " : "or "}
                        <span class="text-[#519afd]">xlr8 --bench</span>{" "}
                        {es ? "y pulsa Enter." : "and press Enter."}
                      </p>
                    </div>
                  ) : (
                    activeBlocks.map((block, index) => (
                      <div
                        key={block.id}
                        class={index > 0 ? `border-t pt-5 ${borderCls}` : ""}
                      >
                        <div class="group flex items-center justify-between gap-2">
                          <div
                            class={`flex flex-wrap items-center gap-2 font-mono text-[11px] ${mutedCls}`}
                          >
                            <span>{block.cwd}</span>
                            <span>·</span>
                            <span>{block.branch}</span>
                            <span>·</span>
                            <span class="tabular-nums">{block.time}</span>
                            <span>·</span>
                            <span class="tabular-nums">{block.duration}</span>
                            <span
                              class={`inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[10px] font-semibold ${
                                block.exitCode === 0
                                  ? "bg-[#3fb950]/15 text-[#3fb950]"
                                  : "bg-[#f85149]/15 text-[#f85149]"
                              }`}
                            >
                              {block.exitCode === 0
                                ? "✓"
                                : `✕ ${block.exitCode}`}
                            </span>
                          </div>

                          <div
                            class={`flex items-center gap-0.5 rounded-[6px] border px-1 py-0.5 opacity-75 transition-opacity group-hover:opacity-100 ${bgWin} ${borderCls}`}
                          >
                            <button
                              type="button"
                              onClick={() =>
                                handleCopy(block.id, block.command)
                              }
                              title={es ? "Copiar comando" : "Copy command"}
                              class={`rounded px-1.5 py-0.5 font-mono text-[10px] transition-colors hover:text-[#519afd] ${mutedCls}`}
                            >
                              {copiedId === block.id
                                ? "✓"
                                : es
                                  ? "Copiar"
                                  : "Copy"}
                            </button>
                            <button
                              type="button"
                              onClick={() => executeCommand(block.command)}
                              title={es ? "Re-ejecutar" : "Re-run"}
                              class={`rounded px-1.5 py-0.5 font-mono text-[10px] transition-colors hover:text-[#519afd] ${mutedCls}`}
                            >
                              ↻
                            </button>
                            <button
                              type="button"
                              onClick={() =>
                                setBlocksByTab((prev) => ({
                                  ...prev,
                                  [activeTab.id]: (
                                    prev[activeTab.id] ?? []
                                  ).map((b) =>
                                    b.id === block.id
                                      ? { ...b, collapsed: !b.collapsed }
                                      : b
                                  )
                                }))
                              }
                              title={
                                block.collapsed
                                  ? es
                                    ? "Expandir"
                                    : "Expand"
                                  : es
                                    ? "Colapsar"
                                    : "Collapse"
                              }
                              class={`rounded px-1.5 py-0.5 font-mono text-[10px] transition-colors hover:text-[#519afd] ${mutedCls}`}
                            >
                              {block.collapsed ? "+" : "−"}
                            </button>
                          </div>
                        </div>

                        <div class="mt-1.5 font-mono text-[13.5px] font-medium">
                          {block.command}
                        </div>

                        {!block.collapsed && (
                          <div class="mt-2.5 space-y-1 font-mono text-[12.5px] leading-relaxed">
                            {block.lines.map((line, i) => (
                              <div
                                key={i}
                                class={
                                  line.tone === "blue"
                                    ? "text-[#58a6ff]"
                                    : line.tone === "green"
                                      ? "text-[#3fb950]"
                                      : line.tone === "red"
                                        ? "text-[#ff7b72]"
                                        : line.tone === "yellow"
                                          ? "text-[#d29922]"
                                          : line.tone === "cyan"
                                            ? "text-[#39c5cf]"
                                            : line.tone === "strong"
                                              ? isLight
                                                ? "text-[#171717]"
                                                : "text-[#ffffff]"
                                              : mutedCls
                                }
                              >
                                {line.text}
                              </div>
                            ))}
                          </div>
                        )}
                      </div>
                    ))
                  )}
                </div>

                {/* Clean xlr8 multiline input — no Run button, no suggestion badges */}
                <div class="px-5 pb-2">
                  <div
                    class={`rounded-[10px] border px-4 py-3 ${bgWin} ${borderCls}`}
                  >
                    <div class="mb-2 flex flex-wrap items-center gap-1.5 font-mono text-[11px]">
                      <span
                        class={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 ${borderCls} ${mutedCls}`}
                      >
                        <LucideIcon
                          name="folder"
                          size={11}
                        />
                        <span>{activeTab.cwd}</span>
                      </span>
                      <span
                        class={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[#519afd] ${borderCls}`}
                      >
                        <LucideIcon
                          name="git-branch"
                          size={11}
                        />
                        <span>{activeTab.branch}</span>
                      </span>
                      <span
                        class={`inline-flex items-center gap-1 rounded-full border px-2 py-0.5 text-[#3fb950] ${borderCls}`}
                      >
                        ✓ 11 ms
                      </span>
                    </div>

                    <div class="relative flex items-start gap-2.5 font-mono text-[13.5px]">
                      <span class="mt-0.5 font-bold text-[#519afd] select-none">
                        &gt;
                      </span>
                      <div class="relative min-w-0 flex-1">
                        {ghostSuggestion && (
                          <div
                            aria-hidden="true"
                            class="pointer-events-none absolute inset-0 whitespace-pre-wrap text-transparent"
                          >
                            <span>{input}</span>
                            <span class={dimCls}>{ghostSuggestion}</span>
                          </div>
                        )}
                        <textarea
                          rows={1}
                          value={input}
                          onInput={(e) =>
                            setInput(
                              (e.currentTarget as HTMLTextAreaElement).value
                            )
                          }
                          onKeyDown={handleKeyDown}
                          placeholder={
                            es
                              ? "Escribe un comando y pulsa Enter..."
                              : "Type a command and press Enter..."
                          }
                          aria-label={
                            es
                              ? "Editor de comandos de xlr8"
                              : "xlr8 command editor"
                          }
                          class="w-full resize-none bg-transparent outline-none placeholder:text-[#737373]"
                        />
                      </div>
                    </div>
                  </div>
                </div>
              </>
            )}

            {mainView === "file" && (
              <div class="flex flex-1 flex-col overflow-hidden">
                <div
                  class={`flex items-center justify-between border-b px-5 py-2.5 font-mono text-xs ${borderCls}`}
                >
                  <div class="flex items-center gap-2">
                    <span class="font-medium">{selectedFile.path}</span>
                    <span
                      class={`rounded border px-1.5 py-0.5 text-[10px] ${borderCls} ${mutedCls}`}
                    >
                      {selectedFile.lang}
                    </span>
                  </div>
                  <button
                    type="button"
                    onClick={() => setMainView("terminal")}
                    class={`text-xs transition-colors hover:text-[#519afd] ${mutedCls}`}
                  >
                    {es ? "Esc · Volver" : "Esc · Back"}
                  </button>
                </div>
                <div class="flex-1 overflow-y-auto p-5 font-mono text-xs leading-relaxed">
                  {selectedFile.lines.map((line, i) => (
                    <div
                      key={i}
                      class="flex gap-4"
                    >
                      <span
                        class={`w-5 shrink-0 text-right tabular-nums select-none ${dimCls}`}
                      >
                        {i + 1}
                      </span>
                      <span
                        class={
                          line.trim().startsWith("//")
                            ? dimCls
                            : line.startsWith("[")
                              ? "text-[#519afd]"
                              : ""
                        }
                      >
                        {line || " "}
                      </span>
                    </div>
                  ))}
                </div>
              </div>
            )}

            {mainView === "diff" && (
              <div class="flex flex-1 flex-col overflow-hidden">
                <div
                  class={`flex items-center justify-between border-b px-5 py-2.5 font-mono text-xs ${borderCls}`}
                >
                  <div class="flex items-center gap-2">
                    <span class="font-medium">{selectedDiff.path}</span>
                    <span class="text-[#3fb950] tabular-nums">
                      +{selectedDiff.added}
                    </span>
                    <span class="text-[#f85149] tabular-nums">
                      −{selectedDiff.removed}
                    </span>
                  </div>
                  <button
                    type="button"
                    onClick={() => setMainView("terminal")}
                    class={`text-xs transition-colors hover:text-[#519afd] ${mutedCls}`}
                  >
                    {es ? "Esc · Volver" : "Esc · Back"}
                  </button>
                </div>
                <div class="flex-1 overflow-y-auto p-5 font-mono text-xs leading-relaxed">
                  {selectedDiff.hunks.map((row, idx) => (
                    <div
                      key={idx}
                      class={`flex gap-3 px-2 py-0.5 ${
                        row.type === "add"
                          ? "bg-[#3fb950]/12 text-[#3fb950]"
                          : row.type === "del"
                            ? "bg-[#f85149]/12 text-[#f85149]"
                            : mutedCls
                      }`}
                    >
                      <span
                        class={`w-5 shrink-0 text-right tabular-nums select-none ${dimCls}`}
                      >
                        {row.oldLine ?? ""}
                      </span>
                      <span
                        class={`w-5 shrink-0 text-right tabular-nums select-none ${dimCls}`}
                      >
                        {row.newLine ?? ""}
                      </span>
                      <span class="w-3 shrink-0 select-none">
                        {row.type === "add"
                          ? "+"
                          : row.type === "del"
                            ? "−"
                            : " "}
                      </span>
                      <span class="truncate">{row.text}</span>
                    </div>
                  ))}
                </div>
              </div>
            )}

            {mainView === "stats" && (
              <div class="flex flex-1 flex-col overflow-y-auto p-6">
                <div
                  class={`flex items-center justify-between border-b pb-3 ${borderCls}`}
                >
                  <div>
                    <h3 class="text-sm font-semibold">
                      {es
                        ? "Stats · Uso local e IA"
                        : "Stats · Local & AI Usage"}
                    </h3>
                    <p class={`text-xs ${mutedCls}`}>
                      {es
                        ? "Datos ilustrativos · Leídos de logs locales"
                        : "Sample data · Read from local logs"}
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={() => setMainView("terminal")}
                    class={`rounded-[6px] border px-2.5 py-1 text-xs transition-colors hover:border-[#519afd] hover:text-[#519afd] ${borderCls} ${mutedCls}`}
                  >
                    {es ? "Volver" : "Back"}
                  </button>
                </div>

                <div class="mt-4 grid grid-cols-2 gap-3 sm:grid-cols-4">
                  {[
                    { label: es ? "Comandos" : "Commands", value: "4,218" },
                    { label: es ? "Éxito" : "Success", value: "96.4 %" },
                    { label: es ? "Tokens IA" : "AI Tokens", value: "1.82 M" },
                    { label: es ? "Costo est." : "Est. Cost", value: "$14.60" }
                  ].map((stat) => (
                    <div
                      key={stat.label}
                      class={`rounded-[6px] border p-3.5 ${bgWin} ${borderCls}`}
                    >
                      <div class="font-mono text-base font-semibold tabular-nums">
                        {stat.value}
                      </div>
                      <div class={`mt-0.5 text-[11px] ${mutedCls}`}>
                        {stat.label}
                      </div>
                    </div>
                  ))}
                </div>

                <div
                  class={`mt-4 rounded-[6px] border p-4 ${bgWin} ${borderCls}`}
                >
                  <div class="mb-3 flex items-center justify-between text-xs">
                    <span class="font-medium">
                      {es ? "Actividad (demo)" : "Activity (demo)"}
                    </span>
                    <span class="font-mono text-[11px] text-[#519afd]">
                      {hoveredHeat ??
                        (es
                          ? "Pasa el cursor sobre un día"
                          : "Hover over a day")}
                    </span>
                  </div>
                  <div class="flex gap-1.5 overflow-x-auto pb-1">
                    {HEATMAP_WEEKS.map((week, wi) => (
                      <div
                        key={wi}
                        class="flex flex-col gap-1.5"
                      >
                        {week.map((level, di) => {
                          const tone =
                            level === 0
                              ? isLight
                                ? "bg-[#e5e5e5]"
                                : "bg-[#262626]"
                              : level === 1
                                ? "bg-[#519afd]/25"
                                : level === 2
                                  ? "bg-[#519afd]/50"
                                  : level === 3
                                    ? "bg-[#519afd]/75"
                                    : "bg-[#519afd]"
                          return (
                            <button
                              key={di}
                              type="button"
                              onMouseEnter={() =>
                                setHoveredHeat(
                                  es
                                    ? `Semana ${wi + 1} · Día ${di + 1}: ${level * 18} cmd`
                                    : `Week ${wi + 1} · Day ${di + 1}: ${level * 18} cmd`
                                )
                              }
                              aria-label={
                                es
                                  ? `Semana ${wi + 1}, día ${di + 1}`
                                  : `Week ${wi + 1}, day ${di + 1}`
                              }
                              class={`h-3.5 w-3.5 rounded-[2px] ${tone}`}
                            />
                          )
                        })}
                      </div>
                    ))}
                  </div>
                </div>
              </div>
            )}

            {mainView === "settings" && (
              <div class="flex flex-1 flex-col overflow-y-auto p-6">
                <div
                  class={`flex items-center justify-between border-b pb-3 ${borderCls}`}
                >
                  <div>
                    <h3 class="text-sm font-semibold">
                      {es ? "Settings · Apariencia" : "Settings · Appearance"}
                    </h3>
                    <p class={`text-xs ${mutedCls}`}>
                      {es
                        ? "Hot-reload en vivo (config.json)"
                        : "Live hot-reload (config.json)"}
                    </p>
                  </div>
                  <button
                    type="button"
                    onClick={() => setMainView("terminal")}
                    class={`rounded-[6px] border px-2.5 py-1 text-xs transition-colors hover:border-[#519afd] hover:text-[#519afd] ${borderCls} ${mutedCls}`}
                  >
                    {es ? "Volver" : "Back"}
                  </button>
                </div>

                <div class="mt-4 space-y-3">
                  <div
                    class={`flex items-center justify-between rounded-[6px] border p-4 ${bgWin} ${borderCls}`}
                  >
                    <div>
                      <div class="text-xs font-medium">
                        {es ? "Tema activo" : "Active theme"}
                      </div>
                      <div class={`text-[11px] ${mutedCls}`}>
                        {es
                          ? "Prueba xlr8 Dark o xlr8 Light al instante"
                          : "Try xlr8 Dark or xlr8 Light instantly"}
                      </div>
                    </div>
                    <div class="flex gap-1.5">
                      <button
                        type="button"
                        onClick={() => setDemoTheme("dark")}
                        class={`rounded-[6px] px-2.5 py-1 text-xs font-medium ${
                          demoTheme === "dark"
                            ? "bg-[#519afd] text-black"
                            : `border ${borderCls} ${mutedCls}`
                        }`}
                      >
                        xlr8 Dark
                      </button>
                      <button
                        type="button"
                        onClick={() => setDemoTheme("light")}
                        class={`rounded-[6px] px-2.5 py-1 text-xs font-medium ${
                          demoTheme === "light"
                            ? "bg-[#519afd] text-black"
                            : `border ${borderCls} ${mutedCls}`
                        }`}
                      >
                        xlr8 Light
                      </button>
                    </div>
                  </div>
                </div>
              </div>
            )}

            {/* Floating Borderless Status Line */}
            {activeTab && (
              <div
                class={`flex h-8 items-center justify-between px-5 font-mono text-[11px] ${mutedCls}`}
              >
                <div class="flex items-center gap-3">
                  <span class="flex items-center gap-1.5">
                    <LucideIcon
                      name="square-terminal"
                      size={12}
                    />
                    <span>{activeTab.shellName}</span>
                  </span>
                  <span class="hidden items-center gap-1.5 sm:inline-flex">
                    <LucideIcon
                      name="folder"
                      size={12}
                    />
                    <span>{activeTab.cwd}</span>
                  </span>
                </div>
                <div class="flex items-center gap-2.5 tabular-nums">
                  <span class="inline-flex items-center gap-1">
                    <LucideIcon
                      name="git-branch"
                      size={12}
                    />
                    <span>
                      {activeTab.branch}
                      {activeTab.gitAhead > 0 && (
                        <span class="ml-1 text-[#519afd]">
                          ↑{activeTab.gitAhead}
                        </span>
                      )}
                    </span>
                  </span>
                  {(activeTab.gitAdd > 0 || activeTab.gitDel > 0) && (
                    <>
                      <span class="h-1.5 w-1.5 rounded-full bg-[#d29922]" />
                      <span>
                        <span class="text-[#3fb950]">+{activeTab.gitAdd}</span>{" "}
                        <span class="text-[#f85149]">−{activeTab.gitDel}</span>
                      </span>
                    </>
                  )}
                </div>
              </div>
            )}
          </div>

          {/* Optional Docked Resizable Browser Panel */}
          {browserOpen && (
            <>
              <div
                role="separator"
                aria-orientation="vertical"
                aria-label="Redimensionar navegador"
                onPointerDown={(e) => {
                  e.preventDefault()
                  dragStartX.current = e.clientX
                  dragStartWidth.current = browserWidth
                  setResizingBrowser(true)
                }}
                class={`hidden w-1.5 shrink-0 cursor-col-resize transition-colors sm:block ${
                  resizingBrowser
                    ? "bg-[#519afd]"
                    : "bg-transparent hover:bg-[#519afd]/70"
                }`}
              />
              <aside
                aria-label="Navegador integrado"
                style={
                  { "--browser-w": `${browserWidth}px` } as Record<
                    string,
                    string
                  >
                }
                class={`flex w-full shrink-0 flex-col border-t sm:w-[var(--browser-w)] sm:border-t-0 sm:border-l ${borderCls} ${bgWin}`}
              >
                <div
                  class={`flex h-10 items-center justify-between gap-1.5 border-b px-2.5 ${borderCls}`}
                >
                  <span
                    class={`truncate rounded border px-2 py-0.5 font-mono text-[11px] ${borderCls}`}
                  >
                    localhost:3000
                  </span>
                  <div class="flex items-center gap-1">
                    <button
                      type="button"
                      onClick={() => setBrowserReloadCount((c) => c + 1)}
                      title="Recargar"
                      class={`rounded px-1.5 py-0.5 font-mono text-[11px] hover:text-[#519afd] ${mutedCls}`}
                    >
                      ↻
                    </button>
                    <button
                      type="button"
                      onClick={() => setBrowserMobile((m) => !m)}
                      class={`rounded px-1.5 py-0.5 font-mono text-[10px] ${
                        browserMobile ? "text-[#519afd]" : mutedCls
                      }`}
                    >
                      {browserMobile ? "375px" : "Full"}
                    </button>
                    <button
                      type="button"
                      onClick={() => setBrowserOpen(false)}
                      aria-label={es ? "Cerrar navegador" : "Close browser"}
                      class={`px-1 hover:text-[#519afd] ${mutedCls}`}
                    >
                      <LucideIcon
                        name="close"
                        size={13}
                      />
                    </button>
                  </div>
                </div>
                <div class="flex flex-1 items-center justify-center p-4">
                  <div
                    class={`w-full rounded-[8px] border p-4 transition-all ${bgWin} ${borderCls} ${
                      browserMobile ? "max-w-[176px]" : "max-w-full"
                    }`}
                  >
                    <div class="flex items-center justify-between font-mono text-[10px]">
                      <span class={dimCls}>
                        reload #{browserReloadCount + 1}
                      </span>
                      <span class="text-[#3fb950]">200 OK</span>
                    </div>
                    <div class="mt-3 font-pixel text-base text-[#519afd]">
                      Next.js 15
                    </div>
                    <p class={`mt-1 text-[11px] leading-relaxed ${mutedCls}`}>
                      {es
                        ? "Turbopack activo en localhost:3000."
                        : "Turbopack running on localhost:3000."}
                    </p>
                  </div>
                </div>
              </aside>
            </>
          )}

          {sidePosition === "right" && sidePanelNode}
        </div>
      )}
    </div>
  )
}
