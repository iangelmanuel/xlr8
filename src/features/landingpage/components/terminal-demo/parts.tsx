import type { ComponentChildren } from "preact"
import { useState } from "preact/hooks"
import { type IconName, LucideIcon } from "./icons"
import {
  type DemoTokens,
  STATE_HOVER,
  STATE_SELECTED,
  withAlpha
} from "./tokens"

/* Shared xlr8 widgets (`src/ui/widgets.rs`) drawn with the demo tokens. */

/** Chip: `chip_background`, a hairline, `RADIUS_SM`, a 14 px icon and a 12 px label. */
export function Chip({
  t,
  icon,
  label,
  color
}: {
  t: DemoTokens
  icon?: IconName
  label: string
  color?: string
}) {
  return (
    <span
      class="inline-flex h-5 shrink-0 items-center gap-1 rounded-[4px] border px-2 text-[12px] leading-4"
      style={{
        background: t.chipBackground,
        borderColor: t.border,
        color: color ?? t.chipText
      }}
    >
      {icon && (
        <LucideIcon
          name={icon}
          size={13}
        />
      )}
      <span class="truncate">{label}</span>
    </span>
  )
}

/** Badge: an icon and a label in a tone over a 14 % tint of it. */
export function Badge({
  icon,
  label,
  color
}: {
  icon?: IconName
  label?: string
  color: string
}) {
  return (
    <span
      class="inline-flex h-5 shrink-0 items-center gap-0.5 rounded-[4px] px-1.5 font-mono text-[11.5px] tabular-nums"
      style={{ color, background: withAlpha(color, 0.14) }}
    >
      {icon && (
        <LucideIcon
          name={icon}
          size={13}
        />
      )}
      {label && <span>{label}</span>}
    </span>
  )
}

/**
 * Square icon button of the bars (`widgets::bar_button`): muted at rest,
 * `accent` with a 10 % overlay on hover, `accent_soft` when selected.
 */
export function BarButton({
  t,
  icon,
  size = 28,
  iconSize = 18,
  label,
  active = false,
  onClick,
  badge,
  children
}: {
  t: DemoTokens
  icon: IconName
  size?: number
  iconSize?: number
  label: string
  active?: boolean
  onClick?: () => void
  badge?: number
  children?: ComponentChildren
}) {
  const [hover, setHover] = useState(false)
  return (
    <button
      type="button"
      onClick={(e) => {
        e.stopPropagation()
        onClick?.()
      }}
      onMouseEnter={() => setHover(true)}
      onMouseLeave={() => setHover(false)}
      title={label}
      aria-label={label}
      aria-pressed={active}
      class="relative flex shrink-0 items-center justify-center rounded-[6px] transition-colors duration-[90ms] focus-visible:outline-2 focus-visible:outline-offset-1"
      style={{
        width: size,
        height: size,
        color: hover ? t.accent : active ? t.fg : t.muted,
        background:
          active || hover
            ? withAlpha(
                t.light ? "#000000" : "#ffffff",
                (active ? STATE_SELECTED : 0) + (hover ? STATE_HOVER : 0)
              )
            : "transparent",
        outlineColor: t.accent
      }}
    >
      <LucideIcon
        name={icon}
        size={iconSize}
      />
      {badge !== undefined && badge > 0 && (
        <span
          class="absolute -top-0.5 -right-1 flex h-3.5 min-w-3.5 items-center justify-center rounded-full px-1 text-[10px] leading-none font-semibold tabular-nums"
          style={{ background: t.accent, color: t.onAccent }}
        >
          {badge}
        </span>
      )}
      {children}
    </button>
  )
}

/** Hover / selected overlay color for list rows and tabs. */
export function stateOverlay(t: DemoTokens, alpha = STATE_HOVER): string {
  return withAlpha(t.light ? "#000000" : "#ffffff", alpha)
}

export { STATE_SELECTED }
