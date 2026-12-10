import type { ComponentChildren } from "preact"
import { useEffect, useRef, useState } from "preact/hooks"
import type { Locale } from "@/libs/i18n"
import ClaudeCodeSession from "./terminal-demo/ClaudeCodeSession"
import CodexSession from "./terminal-demo/CodexSession"
import {
  DiffWindow,
  EditorWindow,
  PaneFrame,
  TerminalHeader,
  tile
} from "./terminal-demo/Mosaic"
import SessionsPanel, { type SessionGroup } from "./terminal-demo/SessionsPanel"
import ShellSession, { type BrowserHit } from "./terminal-demo/ShellSession"
import ToolsPanel, { type ToolsTab } from "./terminal-demo/ToolsPanel"
import {
  BrowserPanel,
  SettingsView,
  StatsView,
  TabItem,
  TrafficLights
} from "./terminal-demo/chrome"
import type { CommandBlock, ShellAction } from "./terminal-demo/commands"
import { BrandLogo, type BrandName, LucideIcon } from "./terminal-demo/icons"
import { BarButton } from "./terminal-demo/parts"
import {
  DARK_TOKENS,
  type DemoTokens,
  LIGHT_TOKENS
} from "./terminal-demo/tokens"
import {
  type Change,
  type Commit,
  INITIAL_CHANGES,
  INITIAL_COMMITS
} from "./terminal-demo/workspace"

/*
 * The hero demo: xlr8 v0.21 drawn with the app's own measures
 * (`src/ui/design.rs`), tokens (`xlr8-dark.json`, `xlr8-light.json`) and
 * layout: the top bar (title or tabs; Sessions, tools panel, Stats,
 * Settings), the Sessions panel with its groups, the mosaic of the shown
 * group's windows (terminals, the code editor, the diff), the status line
 * under it and the tools panel (Source Control, Files, Browser).
 */

type SessionKind = "shell" | "claude" | "codex"
type MainView = "mosaic" | "stats" | "settings"
/** `t:<tab id>`, `file` or `diff`. */
type PaneKey = string

interface DemoTab {
  id: string
  group: string
  kind: SessionKind
  cwd: string
  branch: string
  dirty: boolean
  ahead: number
  added: number
  deleted: number
  bootServer?: boolean
  blocks?: CommandBlock[]
}

interface Group {
  id: string
  name: string
  /** Its windows besides the terminals: the code editor and the diff. */
  file: { files: string[]; active: string } | null
  diff: string | null
  focused: PaneKey
}

const PWSH_BLOCKS: CommandBlock[] = [
  {
    id: "blk-1",
    command: "xlr8 --bench",
    cwd: "~/dev/xlr8-app",
    branch: "main",
    time: "18:04",
    startedAt: 0,
    durationMs: 10_412,
    exitCode: 0,
    lines: [
      [{ text: "adapter  ", tone: "dim" }, { text: "wgpu · Vulkan · Mailbox" }],
      [
        { text: "frame    ", tone: "dim" },
        { text: "p99 " },
        { text: "1.74 ms", tone: "green" },
        { text: " · budget 6.06 ms", tone: "dim" }
      ],
      [
        { text: "idle     ", tone: "dim" },
        { text: "0.0 ms CPU", tone: "green" }
      ]
    ]
  },
  {
    id: "blk-2",
    command: "git status -sb",
    cwd: "~/dev/xlr8-app",
    branch: "main",
    time: "18:05",
    startedAt: 0,
    durationMs: 11,
    exitCode: 0,
    lines: [
      [
        { text: "## " },
        { text: "main", tone: "green" },
        { text: "..." },
        { text: "origin/main", tone: "red" }
      ],
      [{ text: " M", tone: "red" }, { text: " app/page.tsx" }]
    ]
  }
]

const INITIAL_TABS: DemoTab[] = [
  {
    id: "tab-claude",
    group: "g-a",
    kind: "claude",
    cwd: "~/dev/xlr8",
    branch: "feat/v0.16",
    dirty: true,
    ahead: 2,
    added: 12,
    deleted: 3
  },
  {
    id: "tab-pnpm",
    group: "g-b",
    kind: "shell",
    cwd: "~/dev/xlr8-app",
    branch: "main",
    dirty: false,
    ahead: 0,
    added: 0,
    deleted: 0,
    bootServer: true,
    blocks: []
  },
  {
    id: "tab-pwsh",
    group: "g-b",
    kind: "shell",
    cwd: "~/dev/xlr8-app",
    branch: "main",
    dirty: true,
    ahead: 0,
    added: 4,
    deleted: 1,
    blocks: PWSH_BLOCKS
  },
  {
    id: "tab-codex",
    group: "g-c",
    kind: "codex",
    cwd: "~/dev/xlr8",
    branch: "perf/atlas",
    dirty: true,
    ahead: 1,
    added: 8,
    deleted: 3
  }
]

const INITIAL_GROUPS: Group[] = [
  {
    id: "g-a",
    name: "Group A",
    file: null,
    diff: null,
    focused: "t:tab-claude"
  },
  { id: "g-b", name: "Group B", file: null, diff: null, focused: "t:tab-pnpm" },
  { id: "g-c", name: "Group C", file: null, diff: null, focused: "t:tab-codex" }
]

const GROUP_LETTERS = "ABCDEFGH"

/* Both side panels start at the same width, so the mosaic sits centered. */
const PANEL_WIDTH = 280
const PANEL_MIN = 200
const PANEL_MAX = 440

const gcd = (a: number, b: number): number => (b === 0 ? a : gcd(b, a % b))

export default function TerminalDemo({ locale = "en" }: { locale?: Locale }) {
  const es = locale === "es"

  /* Window */
  const [closed, setClosed] = useState(false)
  const [minimized, setMinimized] = useState(false)
  const [maximized, setMaximized] = useState(false)
  const [lightTheme, setLightTheme] = useState(false)
  const t: DemoTokens = lightTheme ? LIGHT_TOKENS : DARK_TOKENS

  /* Side panels */
  const [sessionsOpen, setSessionsOpen] = useState(true)
  const [sessionsRight, setSessionsRight] = useState(false)
  const [sessionsWidth, setSessionsWidth] = useState(PANEL_WIDTH)
  const [toolsOpen, setToolsOpen] = useState(true)
  const [toolsRight, setToolsRight] = useState(true)
  const [toolsWidth, setToolsWidth] = useState(PANEL_WIDTH)
  const [toolsTab, setToolsTab] = useState<ToolsTab>("scm")
  const [resizing, setResizing] = useState<"sessions" | "tools" | null>(null)
  const drag = useRef({ x: 0, w: 0, right: false })
  const [mainView, setMainView] = useState<MainView>("mosaic")

  /* Sessions, groups and the mosaic */
  const [tabs, setTabs] = useState<DemoTab[]>(INITIAL_TABS)
  const [groups, setGroups] = useState<Group[]>(INITIAL_GROUPS)
  const [shownGroup, setShownGroup] = useState("g-a")
  const [paneMax, setPaneMax] = useState<PaneKey | null>(null)
  const [agentBusy, setAgentBusy] = useState<Record<string, boolean>>({})
  const [servers, setServers] = useState<Record<string, boolean>>({
    "tab-pnpm": true
  })
  const [counter, setCounter] = useState(0)

  /* Repository */
  const [changes, setChanges] = useState<Change[]>(INITIAL_CHANGES)
  const [commits, setCommits] = useState<Commit[]>(INITIAL_COMMITS)
  const [ahead, setAhead] = useState(2)

  /* Browser */
  const [browserPath, setBrowserPath] = useState("/")
  const [browserHit, setBrowserHit] = useState<BrowserHit | null>(null)
  const [browserMobile, setBrowserMobile] = useState(false)
  const [navStack, setNavStack] = useState<{ back: string[]; fwd: string[] }>({
    back: [],
    fwd: []
  })
  const [heat, setHeat] = useState<string | null>(null)

  const group = groups.find((g) => g.id === shownGroup) ?? groups[0] ?? null
  const groupTabs = tabs.filter((x) => x.group === group?.id)
  const focusedTab =
    tabs.find((x) => group && `t:${x.id}` === group.focused) ??
    groupTabs[0] ??
    null
  const serverTabId = Object.keys(servers).find((id) => servers[id]) ?? null

  const tabLabel = (tab: DemoTab): { title: string; brand: BrandName } => {
    if (tab.kind === "claude") return { title: "Claude Code", brand: "claude" }
    if (tab.kind === "codex") return { title: "Codex CLI", brand: "codex" }
    if (servers[tab.id]) return { title: "pnpm dev", brand: "pnpm" }
    return { title: "PowerShell", brand: "powershell" }
  }

  const activity = (tab: DemoTab): string | null => {
    if (tab.id === focusedTab?.id) return null
    return agentBusy[tab.id] || servers[tab.id] ? t.accent : null
  }

  /* Drag-resize of the side panels */
  useEffect(() => {
    if (!resizing) return
    const move = (e: PointerEvent) => {
      const dx = e.clientX - drag.current.x
      const w = drag.current.w + (drag.current.right ? -dx : dx)
      if (resizing === "sessions")
        setSessionsWidth(Math.max(PANEL_MIN, Math.min(PANEL_MAX, w)))
      else setToolsWidth(Math.max(PANEL_MIN, Math.min(PANEL_MAX, w)))
    }
    const up = () => setResizing(null)
    window.addEventListener("pointermove", move)
    window.addEventListener("pointerup", up)
    return () => {
      window.removeEventListener("pointermove", move)
      window.removeEventListener("pointerup", up)
    }
  }, [resizing])

  const updateGroup = (id: string, fn: (g: Group) => Group) =>
    setGroups((prev) => prev.map((g) => (g.id === id ? fn(g) : g)))

  const focusPane = (key: PaneKey) => {
    if (group && group.focused !== key)
      updateGroup(group.id, (g) => ({ ...g, focused: key }))
  }

  const showSession = (tabId: string) => {
    const tab = tabs.find((x) => x.id === tabId)
    if (!tab) return
    setShownGroup(tab.group)
    updateGroup(tab.group, (g) => ({ ...g, focused: `t:${tab.id}` }))
    setPaneMax(null)
    setMainView("mosaic")
  }

  const closeSession = (tabId: string) => {
    const tab = tabs.find((x) => x.id === tabId)
    if (!tab) return
    const rest = tabs.filter((x) => x.id !== tabId)
    setTabs(rest)
    setServers((s) => ({ ...s, [tabId]: false }))
    if (paneMax === `t:${tabId}`) setPaneMax(null)
    updateGroup(tab.group, (g) => {
      if (g.focused !== `t:${tabId}`) return g
      const next = rest.find((x) => x.group === g.id)
      return {
        ...g,
        focused: next ? `t:${next.id}` : g.file ? "file" : g.diff ? "diff" : ""
      }
    })
  }

  const newTerminal = (groupId?: string) => {
    const target = groupId ?? group?.id ?? "g-a"
    const id = `tab-new-${counter}`
    setCounter((c) => c + 1)
    setTabs((prev) => [
      ...prev,
      {
        id,
        group: target,
        kind: "shell",
        cwd: "~/dev/xlr8",
        branch: "feat/v0.16",
        dirty: true,
        ahead: 2,
        added: 12,
        deleted: 3,
        blocks: []
      }
    ])
    setShownGroup(target)
    updateGroup(target, (g) => ({ ...g, focused: `t:${id}` }))
    setPaneMax(null)
    setMainView("mosaic")
  }

  const newGroup = () => {
    if (groups.length >= GROUP_LETTERS.length) return
    const id = `g-${Date.now()}`
    const name = `Group ${GROUP_LETTERS[groups.length]}`
    setGroups((prev) => [
      ...prev,
      { id, name, file: null, diff: null, focused: "" }
    ])
    newTerminal(id)
  }

  const openFile = (path: string) => {
    if (!group) return
    updateGroup(group.id, (g) => ({
      ...g,
      file: {
        files: g.file?.files.includes(path)
          ? g.file.files
          : [...(g.file?.files ?? []), path],
        active: path
      },
      focused: "file"
    }))
    setPaneMax(null)
    setMainView("mosaic")
  }

  const openDiff = (path: string) => {
    if (!group) return
    updateGroup(group.id, (g) => ({ ...g, diff: path, focused: "diff" }))
    setPaneMax(null)
    setMainView("mosaic")
  }

  const closePane = (key: PaneKey) => {
    if (!group) return
    if (paneMax === key) setPaneMax(null)
    updateGroup(group.id, (g) => {
      const next = {
        ...g,
        file: key === "file" ? null : g.file,
        diff: key === "diff" ? null : g.diff
      }
      if (g.focused === key)
        next.focused = groupTabs[0] ? `t:${groupTabs[0].id}` : ""
      return next
    })
  }

  const navigate = (path: string, push = true) => {
    if (push && path !== browserPath) {
      setNavStack((s) => ({ back: [...s.back, browserPath], fwd: [] }))
    }
    setBrowserPath(path)
    setBrowserHit({ id: Date.now(), path })
  }

  const openTools = (tab: ToolsTab) => {
    setToolsOpen(true)
    setToolsTab(tab)
  }

  const onShellAction = (action: ShellAction) => {
    switch (action.kind) {
      case "stats":
        setMainView("stats")
        break
      case "settings":
        setMainView("settings")
        break
      case "browser":
        openTools("browser")
        break
      case "diff":
        openTools("scm")
        if (changes[0]) openDiff(changes[0].path)
        break
      case "file":
        openTools("files")
        openFile(action.path)
        break
      case "session": {
        const target = tabs.find((x) => x.kind === action.mode)
        if (target) showSession(target.id)
        break
      }
      default:
        break
    }
  }

  const startResize = (
    which: "sessions" | "tools",
    right: boolean,
    e: PointerEvent
  ) => {
    e.preventDefault()
    drag.current = {
      x: e.clientX,
      w: which === "sessions" ? sessionsWidth : toolsWidth,
      right
    }
    setResizing(which)
  }

  /* Closed window: the session was saved on exit */
  if (closed) {
    return (
      <div
        class="flex h-[360px] flex-col items-center justify-center rounded-[10px] border p-6 text-center"
        style={{ background: t.background, borderColor: t.border, color: t.fg }}
      >
        <BrandLogo
          brand="xlr8"
          size={64}
        />
        <div class="mt-4 text-[16px] font-semibold">
          {es ? "Sesión guardada en 1.26 ms" : "Session saved in 1.26 ms"}
        </div>
        <p
          class="mt-1 text-[13px]"
          style={{ color: t.muted }}
        >
          {es
            ? `${groups.length} grupos y ${tabs.length} terminales, con su scrollback, quedan en disco.`
            : `${groups.length} groups and ${tabs.length} terminals, with their scrollback, are on disk.`}
        </p>
        <button
          type="button"
          onClick={() => {
            setClosed(false)
            setMinimized(false)
          }}
          class="mt-5 h-8 rounded-[6px] px-4 text-[13px] font-medium transition-opacity hover:opacity-90"
          style={{ background: t.accent, color: t.onAccent }}
        >
          {es ? "Reabrir xlr8" : "Reopen xlr8"}
        </button>
      </div>
    )
  }

  /* ---------- The shown group's windows, tiled ---------- */
  const inMosaic = mainView === "mosaic"
  const paneKeys: PaneKey[] = group
    ? [
        ...groupTabs.map((x) => `t:${x.id}`),
        ...(group.file ? ["file"] : []),
        ...(group.diff ? ["diff"] : [])
      ]
    : []
  const visibleKeys =
    paneMax && paneKeys.includes(paneMax) ? [paneMax] : paneKeys
  const multiple = paneKeys.length > 1
  const focusedKey = group?.focused ?? ""
  const columns = tile(visibleKeys)
  const rowUnits = columns.reduce(
    (acc, col) => (acc * col.length) / gcd(acc, col.length),
    1
  )
  const placement = new Map<PaneKey, string[]>()
  columns.forEach((col, ci) =>
    col.forEach((key, ri) => {
      const span = rowUnits / col.length
      placement.set(key, [`${ci + 1}`, `${ri * span + 1} / span ${span}`])
    })
  )

  const topTitle =
    focusedKey === "file" && group?.file
      ? group.file.active.slice(group.file.active.lastIndexOf("/") + 1)
      : focusedKey === "diff" && group?.diff
        ? group.diff.slice(group.diff.lastIndexOf("/") + 1)
        : focusedTab
          ? tabLabel(focusedTab).title
          : "xlr8"

  const toggleMax = (key: PaneKey) =>
    setPaneMax((m) => (m === key ? null : key))

  const sessionGroups: SessionGroup[] = groups.map((g) => ({
    id: g.id,
    name: g.name,
    shown: g.id === group?.id,
    items: tabs
      .filter((x) => x.group === g.id)
      .map((x) => ({
        id: x.id,
        ...tabLabel(x),
        branch: x.branch,
        dirty: x.dirty,
        dot: activity(x),
        active: x.id === focusedTab?.id && g.id === group?.id
      }))
  }))

  const handle = (which: "sessions" | "tools", right: boolean) => (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label={es ? "Redimensionar panel" : "Resize panel"}
      onPointerDown={(e) => startResize(which, right, e)}
      class="relative z-10 -mx-1 hidden w-2 shrink-0 cursor-col-resize md:block"
    >
      <span
        class="absolute inset-y-0 left-1/2 w-0.5 -translate-x-1/2 transition-opacity duration-[90ms]"
        style={{ background: t.accent, opacity: resizing === which ? 1 : 0 }}
      />
    </div>
  )

  const panel = (
    which: "sessions" | "tools",
    right: boolean,
    width: number,
    children: ComponentChildren
  ) => (
    <>
      {right && handle(which, right)}
      <aside
        style={
          { "--w": `${width}px`, borderColor: t.border } as Record<
            string,
            string
          >
        }
        class={`@container hidden min-h-0 shrink-0 flex-col md:flex md:w-[var(--w)] ${
          right ? "border-l" : "border-r"
        }`}
      >
        {children}
      </aside>
      {!right && handle(which, right)}
    </>
  )

  const sessionsNode =
    sessionsOpen &&
    panel(
      "sessions",
      sessionsRight,
      sessionsWidth,
      <SessionsPanel
        t={t}
        es={es}
        groups={sessionGroups}
        side={sessionsRight ? "right" : "left"}
        onMove={() => setSessionsRight((r) => !r)}
        onClose={() => setSessionsOpen(false)}
        onNewTerminal={newTerminal}
        onNewGroup={newGroup}
        onShowGroup={(id) => {
          setShownGroup(id)
          setPaneMax(null)
          setMainView("mosaic")
        }}
        onSelect={showSession}
        onCloseSession={closeSession}
      />
    )

  const activePath =
    focusedKey === "diff"
      ? (group?.diff ?? null)
      : focusedKey === "file"
        ? (group?.file?.active ?? null)
        : null

  const toolsNode =
    toolsOpen &&
    panel(
      "tools",
      toolsRight,
      toolsWidth,
      <ToolsPanel
        t={t}
        es={es}
        tab={toolsTab}
        setTab={setToolsTab}
        side={toolsRight ? "right" : "left"}
        onMove={() => setToolsRight((r) => !r)}
        onClose={() => setToolsOpen(false)}
        branch="feat/v0.16"
        changes={changes}
        setChanges={setChanges}
        commits={commits}
        setCommits={setCommits}
        ahead={ahead}
        setAhead={setAhead}
        openDiff={openDiff}
        openFile={openFile}
        activePath={activePath}
        serversCount={serverTabId ? 1 : 0}
        browser={
          <BrowserPanel
            t={t}
            path={browserPath}
            running={Boolean(serverTabId)}
            mobile={browserMobile}
            canBack={navStack.back.length > 0}
            canForward={navStack.fwd.length > 0}
            onBack={() => {
              const prev = navStack.back[navStack.back.length - 1]
              if (prev === undefined) return
              setNavStack((s) => ({
                back: s.back.slice(0, -1),
                fwd: [browserPath, ...s.fwd]
              }))
              navigate(prev, false)
            }}
            onForward={() => {
              const next = navStack.fwd[0]
              if (next === undefined) return
              setNavStack((s) => ({
                back: [...s.back, browserPath],
                fwd: s.fwd.slice(1)
              }))
              navigate(next, false)
            }}
            onReload={() => navigate(browserPath, false)}
            onNavigate={navigate}
            onToggleMobile={() => setBrowserMobile((m) => !m)}
            onOpenServer={() => serverTabId && showSession(serverTabId)}
            es={es}
          />
        }
      />
    )

  /* A file or diff window of the shown group */
  const viewerPane = (key: "file" | "diff") => {
    if (!group) return null
    const isMax = paneMax === key
    if (key === "file" && group.file) {
      const file = group.file
      return (
        <EditorWindow
          t={t}
          es={es}
          files={file.files}
          active={file.active}
          hasDiff={changes.some((c) => c.path === file.active)}
          multiple={multiple}
          maximized={isMax}
          onSelect={(path) =>
            updateGroup(group.id, (g) => ({
              ...g,
              file: g.file && { ...g.file, active: path }
            }))
          }
          onCloseTab={(path) =>
            updateGroup(group.id, (g) => {
              const files = (g.file?.files ?? []).filter((f) => f !== path)
              if (files.length === 0) {
                return {
                  ...g,
                  file: null,
                  focused: groupTabs[0] ? `t:${groupTabs[0].id}` : ""
                }
              }
              const active =
                g.file?.active === path
                  ? files[files.length - 1]
                  : (g.file?.active ?? files[0])
              return { ...g, file: { files, active } }
            })
          }
          onShowDiff={() => openDiff(file.active)}
          onMaximize={() => toggleMax(key)}
          onClose={() => closePane(key)}
        />
      )
    }
    if (key === "diff" && group.diff) {
      const change = changes.find((c) => c.path === group.diff)
      if (!change) {
        return (
          <div
            class="flex flex-1 flex-col items-center justify-center gap-2 p-4 text-center text-[13px]"
            style={{ color: t.muted }}
          >
            <span>
              {es ? "Sin cambios en este archivo" : "No changes in this file"}
            </span>
            <button
              type="button"
              onClick={() => closePane("diff")}
              class="underline"
            >
              {es ? "Cerrar" : "Close"}
            </button>
          </div>
        )
      }
      return (
        <DiffWindow
          key={change.path}
          t={t}
          change={change}
          multiple={multiple}
          maximized={isMax}
          onShowFile={() => openFile(change.path)}
          onMaximize={() => toggleMax(key)}
          onClose={() => closePane(key)}
        />
      )
    }
    return null
  }

  /* Every terminal of every group stays mounted as a direct child of the
     mosaic grid (so each keeps its state); those not shown are hidden. */
  const terminalPane = (tab: DemoTab) => {
    const key = `t:${tab.id}`
    const place = inMosaic ? placement.get(key) : undefined
    const label = tabLabel(tab)
    return (
      <div
        key={key}
        class={place ? "flex min-h-0 min-w-0" : "hidden"}
        style={place ? { gridColumn: place[0], gridRow: place[1] } : undefined}
      >
        <PaneFrame
          t={t}
          focused={key === focusedKey && multiple}
          onFocus={() => focusPane(key)}
        >
          <TerminalHeader
            t={t}
            brand={label.brand}
            title={label.title}
            focused={key === focusedKey}
            multiple={multiple}
            maximized={paneMax === key}
            onMaximize={() => toggleMax(key)}
            onClose={() => closeSession(tab.id)}
            es={es}
          />
          <div class="flex min-h-0 flex-1 flex-col">
            {tab.kind === "claude" && (
              <ClaudeCodeSession
                locale={locale}
                light={t.light}
                cwd={tab.cwd}
                onActivity={(busy) =>
                  setAgentBusy((b) => ({ ...b, [tab.id]: busy }))
                }
              />
            )}
            {tab.kind === "codex" && (
              <CodexSession
                locale={locale}
                t={t}
                cwd={tab.cwd}
                onActivity={(busy) =>
                  setAgentBusy((b) => ({ ...b, [tab.id]: busy }))
                }
              />
            )}
            {tab.kind === "shell" && (
              <ShellSession
                locale={locale}
                t={t}
                cwd={tab.cwd}
                branch={tab.branch}
                initialBlocks={tab.blocks ?? []}
                bootServer={tab.bootServer}
                browserHit={serverTabId === tab.id ? browserHit : null}
                onAction={onShellAction}
                onServer={(on) => setServers((s) => ({ ...s, [tab.id]: on }))}
              />
            )}
          </div>
        </PaneFrame>
      </div>
    )
  }

  return (
    <div
      class={`overflow-hidden rounded-[10px] border shadow-[0_24px_80px_rgba(0,0,0,0.6)] ${
        resizing ? "cursor-col-resize select-none" : ""
      }`}
      style={{ background: t.background, borderColor: t.border, color: t.fg }}
    >
      {/* Top bar: 40 px, hairline under it; on macOS the traffic lights
          sit in its first 78 px (MACOS_TRAFFIC_LIGHT_INSET) */}
      <div
        class="flex h-10 items-center border-b"
        style={{ borderColor: t.border }}
      >
        <TrafficLights
          es={es}
          minimized={minimized}
          maximized={maximized}
          onClose={() => setClosed(true)}
          onMinimize={() => setMinimized((m) => !m)}
          onZoom={() => {
            setMinimized(false)
            setMaximized((m) => !m)
          }}
        />
        <div class="flex min-w-0 flex-1 items-center gap-1 pr-2">
          {sessionsOpen ? (
            <span class="truncate px-1 text-[14px] font-medium">
              {topTitle}
            </span>
          ) : (
            <div class="flex min-w-0 [scrollbar-width:none] items-center gap-0.5 overflow-x-auto">
              {tabs.map((tab) => {
                const label = tabLabel(tab)
                return (
                  <TabItem
                    key={tab.id}
                    t={t}
                    title={label.title}
                    brand={label.brand}
                    active={tab.id === focusedTab?.id}
                    dot={activity(tab)}
                    onSelect={() => showSession(tab.id)}
                    onClose={() => closeSession(tab.id)}
                    es={es}
                  />
                )
              })}
              <BarButton
                t={t}
                icon="plus"
                label={es ? "Nueva terminal" : "New Terminal"}
                onClick={() => newTerminal()}
              />
            </div>
          )}
        </div>

        {/* Navigation (v0.17.0+); Settings after a divider */}
        <nav
          class="flex shrink-0 items-center gap-1 pr-2"
          aria-label={es ? "Navegación de xlr8" : "xlr8 navigation"}
        >
          <BarButton
            t={t}
            icon="square-terminal"
            label="Sessions (Ctrl+B)"
            active={sessionsOpen}
            onClick={() => setSessionsOpen((o) => !o)}
          />
          <BarButton
            t={t}
            icon="panel-right"
            label="Source Control, Files and Browser (Ctrl+Alt+B)"
            active={toolsOpen}
            onClick={() => setToolsOpen((o) => !o)}
          />
          <BarButton
            t={t}
            icon="chart-column"
            label="Stats"
            active={mainView === "stats"}
            onClick={() =>
              setMainView((v) => (v === "stats" ? "mosaic" : "stats"))
            }
          />
          <span
            class="mx-0.5 h-4 w-px"
            style={{ background: t.border }}
            aria-hidden="true"
          />
          <BarButton
            t={t}
            icon="settings"
            label="Settings (Ctrl+,)"
            active={mainView === "settings"}
            onClick={() =>
              setMainView((v) => (v === "settings" ? "mosaic" : "settings"))
            }
          />
        </nav>
      </div>

      {!minimized && (
        <div
          class={`flex ${maximized ? "h-[760px] lg:h-[820px]" : "h-[600px] lg:h-[660px]"}`}
        >
          {!sessionsRight && sessionsNode}
          {!toolsRight && toolsNode}

          {/* Center: the mosaic (or Stats / Settings) and the status line */}
          <div class="flex min-h-0 min-w-0 flex-1 flex-col">
            {inMosaic && paneKeys.length === 0 && (
              <div
                class="flex flex-1 flex-col items-center justify-center gap-3 p-6 text-center"
                style={{ color: t.muted }}
              >
                <LucideIcon
                  name="square-terminal"
                  size={32}
                />
                <p class="text-[14px]">
                  {es
                    ? "Este grupo no tiene terminales"
                    : "This group has no terminals"}
                </p>
                <button
                  type="button"
                  onClick={() => newTerminal()}
                  class="h-7 rounded-[6px] px-3 text-[13px] font-medium"
                  style={{ background: t.accent, color: t.onAccent }}
                >
                  {es ? "Nueva terminal" : "New terminal"}
                </button>
              </div>
            )}

            <div
              class={
                inMosaic && paneKeys.length > 0
                  ? "grid min-h-0 flex-1 gap-1.5 p-1.5"
                  : "hidden"
              }
              style={{
                gridTemplateColumns: `repeat(${Math.max(1, columns.length)}, minmax(0, 1fr))`,
                gridTemplateRows: `repeat(${rowUnits}, minmax(0, 1fr))`
              }}
            >
              {tabs.map(terminalPane)}
              {(["file", "diff"] as const).map((key) => {
                const place = inMosaic ? placement.get(key) : undefined
                if (!place) return null
                return (
                  <div
                    key={`${group?.id}-${key}`}
                    class="flex min-h-0 min-w-0"
                    style={{ gridColumn: place[0], gridRow: place[1] }}
                  >
                    <PaneFrame
                      t={t}
                      focused={key === focusedKey && multiple}
                      onFocus={() => focusPane(key)}
                    >
                      {viewerPane(key)}
                    </PaneFrame>
                  </div>
                )
              })}
            </div>

            {mainView === "stats" && (
              <StatsView
                t={t}
                heat={heat}
                setHeat={setHeat}
                es={es}
              />
            )}
            {mainView === "settings" && (
              <SettingsView
                t={t}
                light={lightTheme}
                setLight={setLightTheme}
                es={es}
              />
            )}

            {/* Status line: shell, folder; git at the right */}
            {focusedTab && (
              <div
                class="flex h-7 shrink-0 items-center gap-4 px-3 text-[12px]"
                style={{ color: t.muted }}
              >
                <span class="flex shrink-0 items-center gap-1">
                  <BrandLogo
                    brand="powershell"
                    size={14}
                  />
                  <span
                    class="font-medium"
                    style={{ color: t.fg }}
                  >
                    PowerShell
                  </span>
                </span>
                <span class="hidden min-w-0 flex-1 items-center gap-1 sm:flex">
                  <LucideIcon
                    name="folder"
                    size={14}
                  />
                  <span class="truncate font-mono">{focusedTab.cwd}</span>
                  <LucideIcon
                    name="chevron-down"
                    size={14}
                  />
                </span>
                <span class="ml-auto flex shrink-0 items-center gap-1 font-mono tabular-nums">
                  <LucideIcon
                    name="git-branch"
                    size={14}
                  />
                  <span
                    class="font-sans font-medium"
                    style={{ color: t.fg }}
                  >
                    {focusedTab.branch}
                  </span>
                  {(focusedTab.branch === "feat/v0.16"
                    ? ahead
                    : focusedTab.ahead) > 0 && (
                    <span>
                      ↑
                      {focusedTab.branch === "feat/v0.16"
                        ? ahead
                        : focusedTab.ahead}
                    </span>
                  )}
                  {focusedTab.dirty && (
                    <span
                      class="mx-0.5 h-1.5 w-1.5 rounded-full"
                      style={{ background: t.warning }}
                    />
                  )}
                  {focusedTab.added > 0 && (
                    <span style={{ color: t.success }}>
                      +{focusedTab.added}
                    </span>
                  )}
                  {focusedTab.deleted > 0 && (
                    <span style={{ color: t.error }}>
                      −{focusedTab.deleted}
                    </span>
                  )}
                </span>
              </div>
            )}
          </div>

          {toolsRight && toolsNode}
          {sessionsRight && sessionsNode}
        </div>
      )}
    </div>
  )
}
