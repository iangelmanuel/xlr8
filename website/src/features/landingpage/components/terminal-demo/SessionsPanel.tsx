import { useState } from "preact/hooks"
import { CloseX } from "./chrome"
import { BrandLogo, type BrandName, LucideIcon } from "./icons"
import { BarButton, stateOverlay } from "./parts"
import { type DemoTokens, withAlpha } from "./tokens"

/*
 * The Sessions panel (v0.17.0): the terminals under their group's header
 * (chevron, name, count pill; the group the mosaic shows on a soft tint),
 * each row a 52 px slot with the logo of what runs, its activity dot, the
 * title and the branch.
 */

export interface SessionItem {
  id: string
  title: string
  brand: BrandName
  branch: string
  dirty: boolean
  dot: string | null
  active: boolean
}

export interface SessionGroup {
  id: string
  name: string
  shown: boolean
  items: SessionItem[]
}

export default function SessionsPanel({
  t,
  es,
  groups,
  side,
  onMove,
  onClose,
  onNewTerminal,
  onNewGroup,
  onShowGroup,
  onSelect,
  onCloseSession
}: {
  t: DemoTokens
  es: boolean
  groups: SessionGroup[]
  side: "left" | "right"
  onMove: () => void
  onClose: () => void
  onNewTerminal: (groupId?: string) => void
  onNewGroup: () => void
  onShowGroup: (groupId: string) => void
  onSelect: (id: string) => void
  onCloseSession: (id: string) => void
}) {
  const [filter, setFilter] = useState("")
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({})
  const q = filter.trim().toLowerCase()

  return (
    <div class="flex h-full min-h-0 flex-col">
      <div class="box-content flex h-7 items-center gap-0.5 px-2 pt-2">
        <span
          class="flex min-w-0 flex-1 items-center gap-2 pl-1"
          style={{ color: t.muted }}
        >
          <LucideIcon
            name="square-terminal"
            size={14}
          />
          <span
            class="truncate text-[13px] font-semibold"
            style={{ color: t.fg }}
          >
            Sessions
          </span>
        </span>
        <BarButton
          t={t}
          icon="list-tree"
          iconSize={14}
          label="New group (Ctrl+Shift+G)"
          onClick={onNewGroup}
        />
        <BarButton
          t={t}
          icon="plus"
          label="New terminal in this group"
          onClick={() => onNewTerminal()}
        />
        <BarButton
          t={t}
          icon={side === "left" ? "panel-right" : "panel-left"}
          iconSize={14}
          label={side === "left" ? "Move to the right" : "Move to the left"}
          onClick={onMove}
        />
        <BarButton
          t={t}
          icon="close"
          iconSize={14}
          label="Close Sessions"
          onClick={onClose}
        />
      </div>

      <div class="px-2 pt-2">
        <label
          class="flex h-7 items-center gap-2 rounded-[6px] border px-2"
          style={{ borderColor: t.border, color: t.muted }}
        >
          <LucideIcon
            name="search"
            size={14}
          />
          <input
            type="text"
            value={filter}
            onInput={(e) =>
              setFilter((e.currentTarget as HTMLInputElement).value)
            }
            placeholder={es ? "Filtrar sesiones…" : "Filter sessions…"}
            aria-label={es ? "Filtrar sesiones" : "Filter sessions"}
            class="w-full min-w-0 bg-transparent text-[13px] outline-none"
            style={{ color: t.fg }}
          />
        </label>
      </div>

      <div class="min-h-0 flex-1 overflow-y-auto px-1 pt-2 pb-2">
        {groups.map((group) => {
          const items = group.items.filter(
            (s) => !q || `${s.title} ${s.branch}`.toLowerCase().includes(q)
          )
          if (q && items.length === 0) return null
          const isCollapsed = collapsed[group.id] && !q
          return (
            <div
              key={group.id}
              class="mb-1"
            >
              <GroupHead
                t={t}
                name={group.name}
                count={group.items.length}
                shown={group.shown}
                collapsed={Boolean(isCollapsed)}
                onShow={() => onShowGroup(group.id)}
                onToggle={() =>
                  setCollapsed((c) => ({ ...c, [group.id]: !c[group.id] }))
                }
                onAdd={() => onNewTerminal(group.id)}
              />
              {!isCollapsed &&
                items.map((item) => (
                  <SessionRow
                    key={item.id}
                    t={t}
                    item={item}
                    onSelect={() => onSelect(item.id)}
                    onClose={() => onCloseSession(item.id)}
                    es={es}
                  />
                ))}
            </div>
          )
        })}
      </div>
    </div>
  )
}

function GroupHead({
  t,
  name,
  count,
  shown,
  collapsed,
  onShow,
  onToggle,
  onAdd
}: {
  t: DemoTokens
  name: string
  count: number
  shown: boolean
  collapsed: boolean
  onShow: () => void
  onToggle: () => void
  onAdd: () => void
}) {
  const [hover, setHover] = useState(false)
  return (
    <div
      role="button"
      tabIndex={0}
      onClick={onShow}
      onKeyDown={(e) => {
        if (e.key === "Enter") onShow()
      }}
      onMouseEnter={() => setHover(true)}
      onMouseLeave={() => setHover(false)}
      class="mb-0.5 flex h-[26px] cursor-pointer items-center gap-1.5 rounded-[6px] pr-1 pl-1"
      style={{
        background: shown
          ? stateOverlay(t, 0.06)
          : hover
            ? stateOverlay(t, 0.04)
            : "transparent"
      }}
    >
      <button
        type="button"
        aria-label={collapsed ? "Expand" : "Collapse"}
        onClick={(e) => {
          e.stopPropagation()
          onToggle()
        }}
        style={{ color: t.muted }}
      >
        <LucideIcon
          name={collapsed ? "chevron-right" : "chevron-down"}
          size={14}
        />
      </button>
      <span
        class="truncate text-[13px] font-semibold"
        style={{ color: withAlpha(t.fg, 0.95) }}
      >
        {name}
      </span>
      <span
        class="rounded-full px-1.5 text-[12px] leading-4 tabular-nums"
        style={{ background: t.accentSoft, color: t.muted }}
      >
        {count}
      </span>
      <span class="flex-1" />
      {hover && (
        <BarButton
          t={t}
          icon="plus"
          iconSize={14}
          size={22}
          label={`New terminal in ${name}`}
          onClick={onAdd}
        />
      )}
    </div>
  )
}

function SessionRow({
  t,
  item,
  onSelect,
  onClose,
  es
}: {
  t: DemoTokens
  item: SessionItem
  onSelect: () => void
  onClose: () => void
  es: boolean
}) {
  const [hover, setHover] = useState(false)
  return (
    <div
      role="button"
      tabIndex={0}
      onClick={onSelect}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault()
          onSelect()
        }
      }}
      onMouseEnter={() => setHover(true)}
      onMouseLeave={() => setHover(false)}
      class="mb-0.5 flex h-[52px] cursor-pointer items-center gap-2 rounded-[6px] px-2 transition-colors duration-[90ms]"
      style={{
        background: item.active
          ? t.accentSoft
          : hover
            ? stateOverlay(t)
            : "transparent"
      }}
    >
      <span class="relative flex h-7 w-7 shrink-0 items-center justify-center">
        <BrandLogo
          brand={item.brand}
          size={20}
          light={t.light}
          opacity={item.active || hover ? 1 : 0.85}
        />
        {item.dot && (
          <span
            class="absolute right-0 bottom-0 flex h-2.5 w-2.5 items-center justify-center rounded-full"
            style={{ background: item.active ? t.accentSoft : t.background }}
          >
            <span
              class="h-1.5 w-1.5 rounded-full"
              style={{ background: item.dot }}
            />
          </span>
        )}
      </span>
      <span class="min-w-0 flex-1">
        <span
          class={`block truncate text-[13px] leading-5 ${item.active ? "font-semibold" : "font-medium"}`}
          style={{ color: item.active ? t.fg : withAlpha(t.fg, 0.86) }}
        >
          {item.title}
        </span>
        <span
          class="flex items-center gap-0.5 text-[12px] leading-4"
          style={{ color: item.dirty ? t.warning : t.chipText }}
        >
          <LucideIcon
            name="git-branch"
            size={13}
          />
          <span class="truncate">
            {item.branch}
            {item.dirty ? "*" : ""}
          </span>
        </span>
      </span>
      {(item.active || hover) && (
        <CloseX
          t={t}
          size={24}
          label={es ? `Cerrar ${item.title}` : `Close ${item.title}`}
          onClick={onClose}
        />
      )}
    </div>
  )
}
