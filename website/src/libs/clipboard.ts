/**
 * Utilidades mínimas para el portapapeles con fallback automático.
 * Referencia: https://angel-library.vercel.app/general/utils/clipboard
 */

export function isClipboardSupported(): boolean {
  return typeof navigator !== "undefined" && !!navigator.clipboard
}

export async function copyToClipboard(text: string): Promise<boolean> {
  if (isClipboardSupported()) {
    try {
      await navigator.clipboard.writeText(text)
      return true
    } catch {
      // Continúa con el fallback de <textarea> + execCommand
    }
  }

  const textarea = document.createElement("textarea")
  textarea.value = text
  textarea.style.position = "fixed"
  textarea.style.opacity = "0"
  document.body.appendChild(textarea)
  textarea.select()
  const success = document.execCommand("copy")
  textarea.remove()
  return success
}

export async function readFromClipboard(): Promise<string | null> {
  if (!isClipboardSupported()) return null
  try {
    return await navigator.clipboard.readText()
  } catch {
    return null
  }
}
