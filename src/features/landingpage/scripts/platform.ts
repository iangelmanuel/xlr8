import type { Platform } from "@/config/release"

interface UADataNavigator extends Navigator {
  userAgentData?: { platform?: string; mobile?: boolean }
}

/**
 * The visitor's desktop platform, or `null` on mobile and unknown systems
 * (no xlr8 build runs there, so the generic download link stays).
 */
export function detectPlatform(): Platform | null {
  const nav = navigator as UADataNavigator
  if (nav.userAgentData?.mobile) return null
  const ua = navigator.userAgent
  if (/android|iphone|ipad|ipod/i.test(ua)) return null
  const platform = (
    nav.userAgentData?.platform ||
    navigator.platform ||
    ua
  ).toLowerCase()
  if (platform.includes("win")) return "windows"
  if (platform.includes("mac")) {
    // iPadOS reports a Mac platform; a touch screen gives it away.
    return navigator.maxTouchPoints > 1 ? null : "macos"
  }
  if (platform.includes("linux") || platform.includes("x11")) return "linux"
  return null
}
