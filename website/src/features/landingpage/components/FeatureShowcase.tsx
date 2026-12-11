import { useState } from "preact/hooks"

interface ShowcaseItem {
  id: "blocks" | "files" | "browser" | "ai" | "sessions"
  title: string
  shortcut: string
  meta: string
}

const ITEMS: ShowcaseItem[] = [
  {
    id: "blocks",
    title: "Bloques y editor",
    shortcut: "Ctrl+↑/↓",
    meta: "OSC 133 · O(log N)"
  },
  {
    id: "files",
    title: "Files y diffs",
    shortcut: "Ctrl+Shift+G",
    meta: "syntect · similar"
  },
  {
    id: "browser",
    title: "Browser localhost",
    shortcut: "Ctrl+Shift+B",
    meta: "WebView nativo · 0 MB Chromium"
  },
  {
    id: "ai",
    title: "Agentes IA y Stats",
    shortcut: "Stats",
    meta: "Kitty protocol · Logs locales"
  },
  {
    id: "sessions",
    title: "Sesiones y GPU TUI",
    shortcut: "Ctrl+B",
    meta: "2.53 ms snapshot · Box drawing GPU"
  }
]

function ItemIcon({ id }: { id: ShowcaseItem["id"] }) {
  const props = {
    width: 16,
    height: 16,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    "stroke-width": "1.8",
    "stroke-linecap": "round" as const,
    "stroke-linejoin": "round" as const,
    "aria-hidden": "true" as const
  }

  switch (id) {
    case "blocks":
      return (
        <svg {...props}>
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
    case "files":
      return (
        <svg {...props}>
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
    case "browser":
      return (
        <svg {...props}>
          <circle
            cx="12"
            cy="12"
            r="10"
          />
          <path d="M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20" />
          <path d="M2 12h20" />
        </svg>
      )
    case "ai":
      return (
        <svg {...props}>
          <path d="M3 3v16a2 2 0 0 0 2 2h16" />
          <path d="M18 17V9" />
          <path d="M13 17V5" />
          <path d="M8 17v-3" />
        </svg>
      )
    case "sessions":
      return (
        <svg {...props}>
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
  }
}

export default function FeatureShowcase() {
  const [active, setActive] = useState<ShowcaseItem["id"]>("blocks")
  const current = ITEMS.find((i) => i.id === active) ?? ITEMS[0]

  return (
    <div class="grid gap-5 lg:grid-cols-12 lg:items-stretch">
      {/* Left: Crisp visual selector list — zero prose clutter */}
      <div
        class="flex flex-col gap-2 lg:col-span-4"
        role="tablist"
        aria-label="Capacidades de xlr8"
      >
        {ITEMS.map((item) => {
          const isSelected = active === item.id
          return (
            <button
              key={item.id}
              role="tab"
              type="button"
              aria-selected={isSelected}
              onClick={() => setActive(item.id)}
              class={`flex items-center justify-between gap-3 rounded-[10px] border px-4 py-3.5 text-left transition-colors ${
                isSelected
                  ? "border-[#519afd] bg-[#0a0a0a] text-[#519afd]"
                  : "border-[#262626] bg-black text-[#ababab] hover:border-[#383838] hover:text-white"
              }`}
            >
              <div class="flex min-w-0 items-center gap-3">
                <span class="shrink-0">
                  <ItemIcon id={item.id} />
                </span>
                <span class="truncate font-pixel text-sm sm:text-base">
                  {item.title}
                </span>
              </div>
              <span class="xlr8-keycap shrink-0">{item.shortcut}</span>
            </button>
          )
        })}
      </div>

      {/* Right: Visual Live Preview Stage */}
      <div class="flex flex-col justify-between overflow-hidden rounded-[12px] border border-[#262626] bg-[#0a0a0a] lg:col-span-8">
        <div class="flex h-10 items-center justify-between border-b border-[#262626] bg-black px-4 font-mono text-[11px]">
          <span class="font-pixel text-xs text-[#519afd]">{current.title}</span>
          <span class="text-[#737373]">{current.meta}</span>
        </div>

        <div class="flex flex-1 flex-col justify-center p-6 sm:p-8">
          {active === "blocks" && (
            <div class="space-y-4 font-mono text-xs">
              <div class="rounded-[10px] border border-[#262626] bg-black p-4">
                <div class="flex items-center justify-between text-[11px] text-[#ababab]">
                  <span>~/dev/xlr8 · main · 18:04 · 1.41 s</span>
                  <span class="rounded bg-[#3fb950]/15 px-1.5 py-0.5 text-[10px] font-semibold text-[#3fb950]">
                    ✓ exit 0
                  </span>
                </div>
                <div class="mt-2 text-sm font-medium text-white">
                  cargo test --release
                </div>
                <div class="mt-2 text-[#3fb950]">
                  test result: ok. 148 passed; 0 failed
                </div>
              </div>

              <div class="rounded-[10px] border border-[#262626] bg-black px-4 py-3">
                <div class="flex items-center gap-2 text-[13px]">
                  <span class="font-bold text-[#519afd]">&gt;</span>
                  <span class="text-white">git commit -m &quot;feat: </span>
                  <span class="text-[#737373]">
                    v0.16 pure black theme&quot;
                  </span>
                </div>
                <div class="mt-2 flex items-center justify-between text-[10.5px] text-[#737373]">
                  <span>Ghost-text local · Tab acepta</span>
                  <span class="text-[#519afd]">Shift+Enter nueva línea</span>
                </div>
              </div>
            </div>
          )}

          {active === "files" && (
            <div class="grid gap-3 font-mono text-xs sm:grid-cols-12">
              <div class="rounded-[10px] border border-[#262626] bg-black p-3.5 sm:col-span-5">
                <div class="mb-2.5 text-[11px] text-[#737373]">Changes (2)</div>
                <div class="space-y-1">
                  <div class="flex justify-between rounded bg-[#1c1c1c] px-2.5 py-1.5 text-white">
                    <span class="truncate">src/ui/design.rs</span>
                    <span class="text-[#3fb950]">+2</span>
                  </div>
                  <div class="flex justify-between px-2.5 py-1.5 text-[#ababab]">
                    <span class="truncate">config.json</span>
                    <span class="text-[#3fb950]">+1</span>
                  </div>
                </div>
              </div>
              <div class="rounded-[10px] border border-[#262626] bg-black p-3.5 sm:col-span-7">
                <div class="mb-2.5 flex justify-between text-[11px] text-[#ababab]">
                  <span>src/ui/design.rs</span>
                  <span class="text-[#519afd]">Alt+V split</span>
                </div>
                <div class="space-y-1 leading-relaxed">
                  <div class="bg-[#f85149]/12 px-2 py-0.5 text-[#f85149]">
                    − pub bg: #0b0e13
                  </div>
                  <div class="bg-[#3fb950]/12 px-2 py-0.5 text-[#3fb950]">
                    + pub bg: #000000
                  </div>
                  <div class="bg-[#3fb950]/12 px-2 py-0.5 text-[#3fb950]">
                    + pub accent: #519afd
                  </div>
                </div>
              </div>
            </div>
          )}

          {active === "browser" && (
            <div class="rounded-[10px] border border-[#262626] bg-black p-4 font-mono text-xs">
              <div class="flex items-center justify-between border-b border-[#262626] pb-3">
                <div class="flex items-center gap-2">
                  <span class="h-2 w-2 rounded-full bg-[#3fb950]" />
                  <span class="text-white">http://localhost:4321</span>
                </div>
                <div class="flex items-center gap-2 text-[11px]">
                  <span class="text-[#3fb950]">0 errors</span>
                  <span class="xlr8-keycap">F12</span>
                </div>
              </div>
              <div class="mt-4 grid gap-3 sm:grid-cols-2">
                <div class="rounded-[8px] border border-[#262626] bg-[#0a0a0a] p-3.5">
                  <div class="text-[10px] text-[#737373]">AUTO-DETECT</div>
                  <div class="mt-1 font-pixel text-base text-[#519afd]">
                    :4321 · HMR
                  </div>
                </div>
                <div class="rounded-[8px] border border-[#262626] bg-[#0a0a0a] p-3.5">
                  <div class="text-[10px] text-[#737373]">MOTOR NATIVO</div>
                  <div class="mt-1 font-pixel text-base text-[#519afd]">
                    WebView2 / WK
                  </div>
                </div>
              </div>
            </div>
          )}

          {active === "ai" && (
            <div class="space-y-3 font-mono text-xs">
              {[
                {
                  name: "Claude Code",
                  tokens: "1.14 M",
                  cost: "$9.20",
                  pct: 74,
                  color: "bg-[#D97757]"
                },
                {
                  name: "Codex CLI",
                  tokens: "460 K",
                  cost: "$3.80",
                  pct: 42,
                  color: "bg-[#519afd]"
                },
                {
                  name: "Gemini CLI",
                  tokens: "220 K",
                  cost: "$1.60",
                  pct: 24,
                  color: "bg-[#3fb950]"
                }
              ].map((agent) => (
                <div
                  key={agent.name}
                  class="rounded-[10px] border border-[#262626] bg-black p-3.5"
                >
                  <div class="flex items-center justify-between">
                    <span class="font-medium text-white">{agent.name}</span>
                    <span class="text-[#ababab] tabular-nums">
                      {agent.tokens} · {agent.cost}
                    </span>
                  </div>
                  <div class="mt-2.5 h-1.5 w-full overflow-hidden rounded-full bg-[#1c1c1c]">
                    <div
                      class={`h-full rounded-full ${agent.color}`}
                      style={{ width: `${agent.pct}%` }}
                    />
                  </div>
                </div>
              ))}
            </div>
          )}

          {active === "sessions" && (
            <div class="space-y-3 font-mono text-xs">
              <div class="flex items-center justify-between rounded-[8px] border border-[#262626] bg-black px-3.5 py-2.5 text-[11px] text-[#ababab]">
                <span>Session restored · 4 tabs</span>
                <span class="text-[#519afd]">Ctrl+C safe exit</span>
              </div>
              <div class="rounded-[10px] border border-[#262626] bg-black p-5 leading-tight text-[#519afd]">
                <div>╭──────────────────────────────────────╮</div>
                <div class="text-white">
                  │ █▀▀ █ █▀█ ▄▀▀▄ · GPU Box Drawing │
                </div>
                <div class="text-[#ababab]">
                  │ 100 % · 125 % · 150 % sin huecos │
                </div>
                <div>╰──────────────────────────────────────╯</div>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  )
}
