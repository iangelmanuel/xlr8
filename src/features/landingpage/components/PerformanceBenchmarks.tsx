import { useState } from "preact/hooks"
import { BENCHMARK_SUITES } from "@/features/landingpage/data/landing"
import { copyToClipboard } from "@/libs/clipboard"

export default function PerformanceBenchmarks() {
  const [activeId, setActiveId] = useState<string>(BENCHMARK_SUITES[0].id)
  const [copied, setCopied] = useState<boolean>(false)

  const current =
    BENCHMARK_SUITES.find((suite) => suite.id === activeId) ??
    BENCHMARK_SUITES[0]

  const handleCopyCommand = async () => {
    await copyToClipboard(current.command)
    setCopied(true)
    window.setTimeout(() => setCopied(false), 1400)
  }

  return (
    <div class="rounded-[12px] border border-xlr8-border bg-[#0a0a0a]">
      {/* Suite tabs + reproducible command */}
      <div class="flex flex-wrap items-center justify-between gap-3 border-b border-xlr8-border px-4 py-3 sm:px-5">
        <div
          role="tablist"
          aria-label="Suites de benchmarks de xlr8"
          class="flex flex-wrap gap-1.5"
        >
          {BENCHMARK_SUITES.map((suite) => {
            const active = suite.id === current.id
            return (
              <button
                key={suite.id}
                role="tab"
                type="button"
                aria-selected={active}
                onClick={() => setActiveId(suite.id)}
                class={`rounded-[6px] px-3 py-1.5 font-mono text-xs transition-colors ${
                  active
                    ? "bg-xlr8-blue font-semibold text-black"
                    : "border border-xlr8-border bg-black text-xlr8-muted hover:border-xlr8-blue hover:text-white"
                }`}
              >
                {suite.command}
              </button>
            )
          })}
        </div>

        <button
          type="button"
          onClick={handleCopyCommand}
          class="inline-flex items-center gap-2 rounded-md border border-xlr8-border bg-black px-3 py-1.5 font-mono text-xs text-xlr8-muted transition-colors hover:border-xlr8-blue hover:text-white"
        >
          <span>{copied ? "Copiado" : "Copiar comando"}</span>
        </button>
      </div>

      {/* Compact metric grid — visual bars, zero paragraphs */}
      <div class="grid gap-3 p-4 sm:grid-cols-2 sm:p-5">
        {current.metrics.map((metric) => (
          <div
            key={metric.label}
            class="rounded-[8px] border border-xlr8-border bg-black p-4"
          >
            <div class="flex items-baseline justify-between gap-3">
              <span class="font-mono text-xs text-xlr8-fg">{metric.label}</span>
              <span class="font-pixel text-xl text-xlr8-blue tabular-nums">
                {metric.value}
              </span>
            </div>

            <div class="mt-3 h-1.5 w-full overflow-hidden rounded-full bg-[#1c1c1c]">
              <div
                class="h-full rounded-full bg-xlr8-blue transition-all duration-300"
                style={{
                  width: `${Math.max(4, Math.min(100, metric.ratio))}%`
                }}
              />
            </div>

            <div class="mt-2 font-mono text-[11px] text-xlr8-dim">
              {metric.budget}
            </div>
          </div>
        ))}
      </div>
    </div>
  )
}
