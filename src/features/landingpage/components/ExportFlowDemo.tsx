import { useState } from "preact/hooks"
import { copyToClipboard } from "@/libs/clipboard"

type TargetOS = "macOS" | "Linux" | "Windows"

const BUNDLE_ITEMS = [
  { name: "config.json", detail: "Fuente, layout y atajos" },
  { name: "themes/mi-tema.json", detail: "Paleta personalizada" },
  { name: "profiles.json", detail: "Shells y directorios" },
  { name: "keybindings.json", detail: "Atajos propios" }
]

export default function ExportFlowDemo() {
  const [stage, setStage] = useState<"idle" | "exporting" | "synced">("synced")
  const [targetOs, setTargetOs] = useState<TargetOS>("macOS")
  const [copiedCmd, setCopiedCmd] = useState<boolean>(false)

  const triggerTransfer = (os?: TargetOS) => {
    if (os) setTargetOs(os)
    setStage("exporting")
    window.setTimeout(() => {
      setStage("synced")
    }, 850)
  }

  const handleCopyExport = async () => {
    await copyToClipboard("xlr8 export --out xlr8-bundle.json")
    setCopiedCmd(true)
    window.setTimeout(() => setCopiedCmd(false), 1400)
  }

  return (
    <div class="space-y-10">
      {/* Interactive 3-column flow on pure black — no boxy card walls */}
      <div class="grid items-center gap-8 lg:grid-cols-12">
        {/* Origin machine */}
        <div class="lg:col-span-4">
          <div class="flex items-center justify-between font-mono text-xs text-xlr8-dim">
            <span>EQUIPO ACTUAL</span>
            <span class="text-white">Windows</span>
          </div>
          <div class="mt-4 divide-y divide-xlr8-border/60 border-y border-xlr8-border/60">
            {BUNDLE_ITEMS.map((item) => (
              <div
                key={item.name}
                class="flex items-center justify-between py-3 font-mono text-xs"
              >
                <span class="text-white">{item.name}</span>
                <span class="text-xlr8-dim">{item.detail}</span>
              </div>
            ))}
          </div>
        </div>

        {/* Animated Transfer Bridge */}
        <div class="flex flex-col items-center justify-center gap-4 lg:col-span-4">
          <div class="relative flex w-full items-center justify-center py-2">
            <div class="h-px w-full bg-xlr8-border" />
            <div
              class={`absolute left-0 h-[2px] bg-xlr8-blue transition-all duration-700 ease-out ${
                stage === "exporting"
                  ? "w-1/2 opacity-100"
                  : stage === "synced"
                    ? "w-full opacity-100"
                    : "w-0 opacity-0"
              }`}
            />
            <button
              type="button"
              onClick={() => triggerTransfer()}
              class="relative z-10 inline-flex items-center gap-2 rounded-full border border-xlr8-blue bg-black px-4 py-2 font-mono text-xs text-white transition-transform hover:scale-105 active:scale-95"
            >
              <span
                class={`h-2 w-2 rounded-full ${
                  stage === "exporting"
                    ? "animate-ping bg-xlr8-blue"
                    : "bg-[#3fb950]"
                }`}
              />
              <span>xlr8-bundle.json</span>
              <span class="text-xlr8-dim">4.2 KB</span>
            </button>
          </div>

          <button
            type="button"
            onClick={() => triggerTransfer()}
            class="font-mono text-xs text-xlr8-blue transition-opacity hover:opacity-80"
          >
            {stage === "exporting"
              ? "Empaquetando configuración..."
              : "↻ Simular exportación"}
          </button>
        </div>

        {/* Destination machine */}
        <div class="lg:col-span-4">
          <div class="flex items-center justify-between font-mono text-xs">
            <span class="text-xlr8-dim">NUEVA MÁQUINA</span>
            <div class="flex items-center gap-1">
              {(["macOS", "Linux", "Windows"] as const).map((os) => (
                <button
                  key={os}
                  type="button"
                  onClick={() => triggerTransfer(os)}
                  class={`rounded-full px-2.5 py-0.5 text-[11px] transition-colors ${
                    targetOs === os
                      ? "bg-xlr8-blue font-semibold text-black"
                      : "text-xlr8-muted hover:text-white"
                  }`}
                >
                  {os}
                </button>
              ))}
            </div>
          </div>

          <div
            class={`mt-4 rounded-[10px] border p-5 font-mono text-xs transition-all duration-500 ${
              stage === "synced"
                ? "border-xlr8-blue/60 bg-[#0a0a0a] opacity-100"
                : "border-xlr8-border bg-black opacity-50"
            }`}
          >
            <div class="flex items-center justify-between">
              <span class="text-white">xlr8 · {targetOs}</span>
              <span
                class={stage === "synced" ? "text-[#3fb950]" : "text-xlr8-blue"}
              >
                {stage === "synced" ? "● Idéntica" : "◌ Importando..."}
              </span>
            </div>
            <div class="mt-4 space-y-1.5 text-[11.5px] text-xlr8-muted">
              <div>
                <span class="text-xlr8-blue">✓</span> Tema propio aplicado
              </div>
              <div>
                <span class="text-xlr8-blue">✓</span> Layout y paneles
                restaurados
              </div>
              <div>
                <span class="text-xlr8-blue">✓</span> Atajos y perfiles listos
              </div>
            </div>
          </div>
        </div>
      </div>

      {/* Single clean CLI strip */}
      <div class="flex flex-wrap items-center justify-between gap-4 border-t border-xlr8-border/60 pt-6 font-mono text-xs">
        <div class="flex flex-wrap items-center gap-3 text-xlr8-muted">
          <span>
            <span class="text-xlr8-blue">$</span> xlr8 export --out
            xlr8-bundle.json
          </span>
          <span class="text-xlr8-dim">→</span>
          <span>
            <span class="text-xlr8-blue">$</span> xlr8 import xlr8-bundle.json
          </span>
        </div>
        <button
          type="button"
          onClick={handleCopyExport}
          class="text-xlr8-blue transition-opacity hover:opacity-80"
        >
          {copiedCmd ? "Copiado ✓" : "Copiar comando"}
        </button>
      </div>
    </div>
  )
}
