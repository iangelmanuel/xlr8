/**
 * Utilidades mínimas y declarativas para manipular el DOM.
 * Referencia: https://angel-library.vercel.app/general/utils/dom
 */

export function $<T extends Element = HTMLElement>(
  selector: string,
  root: ParentNode = document
): T {
  const el = root.querySelector<T>(selector)
  if (!el) throw new Error(`DOM: elemento no encontrado: ${selector}`)
  return el
}

export function $opt<T extends Element = HTMLElement>(
  selector: string,
  root: ParentNode = document
): T | null {
  return root.querySelector<T>(selector)
}

export function $$<T extends Element = HTMLElement>(
  selector: string,
  root: ParentNode = document
): T[] {
  return Array.from(root.querySelectorAll<T>(selector))
}

export function show(el: HTMLElement | HTMLElement[]): void {
  const elementos = Array.isArray(el) ? el : [el]
  elementos.forEach((e) => {
    e.hidden = false
  })
}

export function hide(el: HTMLElement | HTMLElement[]): void {
  const elementos = Array.isArray(el) ? el : [el]
  elementos.forEach((e) => {
    e.hidden = true
  })
}

export function getCssVar(
  el: Element | null | undefined,
  varName: string,
  fallback = ""
): string {
  if (!el) return fallback
  return getComputedStyle(el).getPropertyValue(varName).trim() || fallback
}

export function on<K extends keyof HTMLElementEventMap>(
  el: HTMLElement | Window | Document | null | undefined,
  type: K,
  listener: (ev: HTMLElementEventMap[K]) => void,
  options?: AddEventListenerOptions
): () => void {
  if (!el) return () => {}
  el.addEventListener(type as string, listener as EventListener, options)
  return () => {
    el.removeEventListener(type as string, listener as EventListener, options)
  }
}

export function onAll<K extends keyof HTMLElementEventMap>(
  el: HTMLElement | Window | Document | null | undefined,
  types: K[],
  listener: (ev: HTMLElementEventMap[K]) => void,
  options?: AddEventListenerOptions
): () => void {
  const remover = types.map((type) => on(el, type, listener, options))
  return () => remover.forEach((remove) => remove())
}

export function onVisible(
  el: Element | null | undefined,
  callback: (visible: boolean) => void,
  options?: IntersectionObserverInit
): () => void {
  if (!el) return () => {}
  const observer = new IntersectionObserver(
    ([entry]) => callback(entry.isIntersecting),
    options
  )
  observer.observe(el)
  return () => observer.disconnect()
}

export function onResize(
  el: Element | null | undefined,
  callback: (rect: DOMRect) => void
): () => void {
  if (!el) return () => {}
  const observer = new ResizeObserver(() =>
    callback(el.getBoundingClientRect())
  )
  observer.observe(el)
  return () => observer.disconnect()
}

export function onMutation(
  el: Element | null | undefined,
  callback: (cambios: MutationRecord[]) => void,
  options: MutationObserverInit = {
    attributes: true,
    childList: true,
    subtree: true
  }
): () => void {
  if (!el) return () => {}
  const observer = new MutationObserver(callback)
  observer.observe(el, options)
  return () => observer.disconnect()
}
