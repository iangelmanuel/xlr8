/**
 * Utilidades mínimas sobre localStorage y sessionStorage con serialización JSON segura.
 * Referencia: https://angel-library.vercel.app/general/utils/storage
 */

export function isStorageAvailable(storage: Storage): boolean {
  try {
    const testKey = "__storage_test__"
    storage.setItem(testKey, "1")
    storage.removeItem(testKey)
    return true
  } catch {
    return false
  }
}

export function getStorageItem<T>(
  key: string,
  fallback: T,
  storage: Storage = localStorage
): T {
  try {
    const raw = storage.getItem(key)
    return raw === null ? fallback : (JSON.parse(raw) as T)
  } catch {
    return fallback
  }
}

export function setStorageItem<T>(
  key: string,
  value: T,
  storage: Storage = localStorage
): void {
  try {
    storage.setItem(key, JSON.stringify(value))
  } catch {
    // Fallo silencioso si la cuota está excedida o el storage no está disponible
  }
}

export function removeStorageItem(
  key: string,
  storage: Storage = localStorage
): void {
  storage.removeItem(key)
}
