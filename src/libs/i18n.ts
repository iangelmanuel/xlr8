export type Locale = "en" | "es"

export const DEFAULT_LOCALE: Locale = "en"
export const LOCALES: readonly Locale[] = ["en", "es"] as const

export function normalizeLocale(value?: string | null): Locale {
  return value === "es" ? "es" : "en"
}

export function getLocaleFromPathname(pathname: string): Locale {
  return pathname === "/es" || pathname.startsWith("/es/") ? "es" : "en"
}

export function getLocaleFromUrl(url: URL): Locale {
  return getLocaleFromPathname(url.pathname)
}

export function stripLocalePrefix(pathname: string): string {
  if (pathname === "/es" || pathname === "/es/") return "/"
  if (pathname.startsWith("/es/")) return pathname.slice(3)
  return pathname || "/"
}

export function localizePath(path: string, locale: Locale): string {
  const normalized = path.startsWith("/") ? path : `/${path}`
  const basePath = stripLocalePrefix(normalized)
  if (locale === "en") return basePath
  return basePath === "/" ? "/es" : `/es${basePath}`
}

export function getAlternateUrls(pathname: string, siteUrl: string) {
  const basePath = stripLocalePrefix(pathname)
  const cleanSite = siteUrl.replace(/\/$/, "")
  const enPath = basePath === "/" ? "" : basePath
  const esPath = basePath === "/" ? "/es" : `/es${basePath}`

  return {
    en: `${cleanSite}${enPath || "/"}`,
    es: `${cleanSite}${esPath}`,
    xDefault: `${cleanSite}${enPath || "/"}`
  }
}

/**
 * Synchronous inline script injected in <head> for static sites.
 * Redirects first-visit Spanish-speaking users (browser language or timezone)
 * from English root URLs to /es counterparts without showing any UI switcher.
 * If the user manually navigates to / later in the session, the redirect does
 * not trigger again.
 */
export const AUTO_LOCALE_REDIRECT_SCRIPT = `(function(){try{var K="xlr8_i18n_init",p=window.location.pathname||"/",isEs=p==="/es"||p.indexOf("/es/")===0;if(isEs){sessionStorage.setItem(K,"1");return}if(sessionStorage.getItem(K)==="1")return;sessionStorage.setItem(K,"1");var ls=navigator.languages&&navigator.languages.length?navigator.languages:[navigator.language||""],esLang=false;for(var i=0;i<ls.length;i++){if(String(ls[i]).toLowerCase().indexOf("es")===0){esLang=true;break}}var tz="";try{tz=Intl.DateTimeFormat().resolvedOptions().timeZone||""}catch(e){}var esTz=/^(Europe\\/Madrid|Atlantic\\/Canary|Africa\\/Ceuta|America\\/(Mexico_City|Cancun|Merida|Monterrey|Matamoros|Chihuahua|Ciudad_Juarez|Ojinaga|Mazatlan|Bahia_Banderas|Hermosillo|Tijuana|Bogota|Lima|Santiago|Punta_Arenas|Easter|Argentina\\/|Buenos_Aires|Caracas|La_Paz|Asuncion|Montevideo|Guayaquil|Galapagos|Guatemala|Tegucigalpa|El_Salvador|Managua|Costa_Rica|Panama|Havana|Santo_Domingo|Puerto_Rico))/;if(!esLang&&!esTz.test(tz))return;window.location.replace("/es"+(p==="/"?"":p)+window.location.search+window.location.hash)}catch(e){}})();`
