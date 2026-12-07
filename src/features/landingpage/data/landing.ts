export interface DemoFile {
  path: string
  name: string
  folder: string
  lang: string
  gitStatus?: "M" | "A"
  lines: string[]
}

export interface DemoDiffFile {
  path: string
  added: number
  removed: number
  hunks: Array<{
    type: "ctx" | "add" | "del"
    oldLine: number | null
    newLine: number | null
    text: string
  }>
}

export const DEMO_FILES: DemoFile[] = [
  {
    path: "Cargo.toml",
    name: "Cargo.toml",
    folder: "",
    lang: "TOML",
    lines: [
      "[package]",
      'name = "xlr8"',
      'version = "0.16.0"',
      'edition = "2024"',
      'rust-version = "1.85"',
      "",
      "[dependencies]",
      'wgpu = "25"',
      'winit = "0.30"',
      'alacritty_terminal = "0.26.0"',
      'cosmic-text = "0.14"',
      'portable-pty = "0.9.0"',
      'wry = { version = "0.57.4", optional = true }',
      "",
      "[profile.release]",
      "lto = true",
      "codegen-units = 1",
      "strip = true"
    ]
  },
  {
    path: "config.json",
    name: "config.json",
    folder: "",
    lang: "JSON",
    gitStatus: "M",
    lines: [
      "{",
      '  "theme": "xlr8 Dark",',
      '  "layout": "both",',
      '  "font": {',
      '    "family": "Geist Mono",',
      '    "size": 15,',
      '    "builtin_box_drawing": true',
      "  },",
      '  "blocks": {',
      '    "enabled": true,',
      '    "scrollback_lines": 10000',
      "  },",
      '  "ui": {',
      '    "smooth_scroll": true,',
      '    "animations": "on"',
      "  }",
      "}"
    ]
  },
  {
    path: "src/ui/design.rs",
    name: "design.rs",
    folder: "src/ui",
    lang: "Rust",
    gitStatus: "M",
    lines: [
      "// Sistema de diseño GPU de xlr8 (v0.16)",
      "pub const SPACE: [f32; 8] = [0.0, 2.0, 4.0, 8.0, 12.0, 16.0, 24.0, 32.0];",
      "pub const RADIUS_SM: f32 = 4.0;",
      "pub const RADIUS_MD: f32 = 6.0;",
      "pub const RADIUS_LG: f32 = 10.0;",
      "pub const BORDER_HAIRLINE: f32 = 1.0;",
      "",
      "pub struct Palette {",
      "  pub bg: u32,       // #000000",
      "  pub surface: u32,  // #0b0e13",
      "  pub hairline: u32, // #1c2330",
      "  pub accent: u32,   // #2f6feb",
      "}"
    ]
  },
  {
    path: "src/renderer/atlas.rs",
    name: "atlas.rs",
    folder: "src/renderer",
    lang: "Rust",
    lines: [
      "// Atlas de glifos con empaquetado etagere + swash",
      "pub struct GlyphAtlas {",
      "  allocator: etagere::AtlasAllocator,",
      "  texture: wgpu::Texture,",
      "  cache_hits: u64,",
      "}",
      "",
      "// Solo las filas dañadas se reconstruyen.",
      "// En reposo, xlr8 consume 0.0 ms de CPU."
    ]
  }
]

export const DEMO_DIFFS: DemoDiffFile[] = [
  {
    path: "src/ui/design.rs",
    added: 2,
    removed: 1,
    hunks: [
      { type: "ctx", oldLine: 7, newLine: 7, text: "pub struct Palette {" },
      {
        type: "del",
        oldLine: 8,
        newLine: null,
        text: "  pub bg: u32,       // #0a0c10"
      },
      {
        type: "add",
        oldLine: null,
        newLine: 8,
        text: "  pub bg: u32,       // #000000 (negro puro v0.16)"
      },
      {
        type: "add",
        oldLine: null,
        newLine: 9,
        text: "  pub accent: u32,   // #2f6feb"
      },
      { type: "ctx", oldLine: 9, newLine: 10, text: "}" }
    ]
  },
  {
    path: "config.json",
    added: 1,
    removed: 0,
    hunks: [
      { type: "ctx", oldLine: 4, newLine: 4, text: '  "font": {' },
      {
        type: "ctx",
        oldLine: 5,
        newLine: 5,
        text: '    "family": "Geist Mono",'
      },
      {
        type: "add",
        oldLine: null,
        newLine: 6,
        text: '    "builtin_box_drawing": true'
      },
      { type: "ctx", oldLine: 6, newLine: 7, text: "  }," }
    ]
  }
]

export const QUICK_COMMANDS = [
  "help",
  "xlr8 --bench",
  "git status",
  "claude",
  "cat config.json",
  "ls",
  "stack",
  "clear"
] as const

export const KNOWN_COMMANDS = [
  "help",
  "xlr8 --bench",
  "xlr8 --bench typing",
  "xlr8 --bench session",
  "xlr8 --list-profiles",
  "git status",
  "git diff",
  "ls",
  "cat config.json",
  "cat Cargo.toml",
  "claude",
  "stack",
  "about",
  "stats",
  "browser",
  "clear"
] as const

export interface FeaturePillar {
  id: string
  title: string
  summary: string
  details: string[]
  shortcut?: string
  meta: string
}

export const HOW_IT_WORKS_PILLARS: FeaturePillar[] = [
  {
    id: "blocks",
    title: "Bloques de comandos y editor multilínea",
    summary:
      "Cada comando ejecutado en PowerShell, Bash, Zsh o Fish se agrupa en un bloque navegable con directorio, rama git, hora, duración y código de salida. El editor multilínea se aparta automáticamente al abrir TUIs como vim, htop o Claude Code.",
    details: [
      "Scroll virtual O(log N) sin duplicación de celdas incluso en bloques de 100,000 líneas",
      "Sugerencias ghost-text basadas en historial por frecencia y proyecto git, 100 % local",
      "Completado estilo Zsh con Tab para ejecutables, ramas git, scripts pnpm/npm y cargo"
    ],
    shortcut: "Ctrl+↑ / ↓",
    meta: "OSC 133 · OSC 633 · Sin tocar tus dotfiles"
  },
  {
    id: "panels",
    title: "Sessions, Files y Changes en el mismo lienzo",
    summary:
      "Abre los paneles laterales juntos o por separado, muévelos a la izquierda o a la derecha y hazlos flotar cuando quieras. Explora repositorios de hasta 50,000 rutas respetando .gitignore y revisa diffs sin salir de la terminal.",
    details: [
      "Visor de código de solo lectura con ~200 gramáticas de resaltado usando tu tema activo",
      "Diffs inline o lado a lado con palabras modificadas y navegación por hunks (F7)",
      "Abre cualquier archivo en la línea exacta en VS Code, Cursor, Zed, Neovim o Helix"
    ],
    shortcut: "Ctrl+Shift+E / G",
    meta: "syntect · two-face · similar"
  },
  {
    id: "browser",
    title: "Navegador integrado para tu localhost",
    summary:
      "Previsualiza tus servidores locales acoplados junto a la terminal o en ventana flotante. xlr8 detecta puertos activos en tus pestañas y recarga automáticamente cuando el servidor reinicia.",
    details: [
      "Escaneo automático de localhost, 127.0.0.1 y 0.0.0.0 sin penalizar el throughput",
      "Viewports móvil/tablet, zoom, badge de errores de consola y DevTools con F12",
      "Usa el WebView nativo del sistema (WebView2 / WKWebView / WebKitGTK): cero carga si está cerrado"
    ],
    shortcut: "Ctrl+Shift+B",
    meta: "wry · 0 MB de Chromium empaquetado"
  },
  {
    id: "ai-stats",
    title: "Diseñada para agentes de IA y métricas reales",
    summary:
      "Ejecuta Claude Code, Codex CLI, Gemini CLI y OpenCode de forma nativa con protocolo de teclado Kitty (Shift+Enter) y arte TUI sin cortes. La vista Stats lee los logs locales para mostrarte uso real.",
    details: [
      "Tokens consumidos, costo estimado, tiempo activo y prompts enviados por agente y modelo",
      "Mapa anual de actividad, comandos más lentos, tasa de éxito y directorios frecuentes",
      "Cada sesión muestra el logo oficial de la herramienta o shell que corre en ella"
    ],
    shortcut: "Top bar · Stats",
    meta: "history.json · stats.json · ai_usage.json"
  },
  {
    id: "sessions",
    title: "Sesiones persistentes y cierre seguro",
    summary:
      "Al reabrir xlr8 recuperas tu ventana, paneles, pestañas, perfiles, archivos abiertos y la salida previa con colores y bloques bajo una banda de sesión restaurada.",
    details: [
      "Guardado incremental fuera del hilo de UI (máximo 10 s de pérdida ante un corte)",
      "Al cerrar envía Ctrl+C de forma segura a los procesos activos antes de finalizar",
      "Notificaciones de escritorio para comandos largos (>10 s) y secuencias OSC 9 / 777"
    ],
    shortcut: "Ctrl+B",
    meta: "2.53 ms snapshot incremental"
  },
  {
    id: "rendering",
    title: "Arte TUI sin cortes y configuración en vivo",
    summary:
      "Caracteres box-drawing, bloques, mosaicos, Braille y Powerline se dibujan por código en GPU al tamaño exacto de celda para que los logos y gráficos TUI nunca tengan huecos a ningún escalado.",
    details: [
      "10 temas integrados (xlr8 Dark/Light, Catppuccin, Dracula, Nord, Gruvbox, Tokyo Night)",
      "Centro de ajustes visual (Ctrl+,) y edición directa de config.json con hot-reload en <45 ms",
      "Exporta e importa toda tu configuración y temas en un solo archivo"
    ],
    shortcut: "Ctrl+,",
    meta: "wgpu · SDF instanciado · DPI preciso"
  }
]

export interface BenchmarkMetric {
  label: string
  value: string
  budget: string
  ratio: number
  note: string
}

export interface BenchmarkSuite {
  id: string
  command: string
  title: string
  description: string
  metrics: BenchmarkMetric[]
}

export const BENCHMARK_SUITES: BenchmarkSuite[] = [
  {
    id: "throughput",
    command: "xlr8 --bench",
    title: "Renderizado GPU y flujo de 100 MB",
    description:
      "Vuelca 100 MB de salida real con colores 16/256/truecolor, atributos y CJK a través del PTY real midiendo el tiempo de CPU por frame.",
    metrics: [
      {
        label: "Tiempo de frame p99",
        value: "1.84 ms",
        budget: "Meta < 8 ms (165 Hz = 6.06 ms)",
        ratio: 23,
        note: "Reconstruye solo las líneas dañadas en un pase SDF instanciado"
      },
      {
        label: "Tiempo medio de frame",
        value: "1.15 ms",
        budget: "Meta < 4 ms",
        ratio: 15,
        note: "Sin pases redundantes ni re-shaping en aciertos del atlas"
      },
      {
        label: "Uso de CPU en reposo",
        value: "0.0 ms",
        budget: "Medido durante 10 s inactivos",
        ratio: 2,
        note: "Nada anima en reposo; el bucle espera eventos del SO"
      },
      {
        label: "Búsqueda en 10,000 líneas",
        value: "~17 ms",
        budget: "Meta < 50 ms",
        ratio: 34,
        note: "Búsqueda literal hasta el inicio del scrollback completo"
      }
    ]
  },
  {
    id: "typing",
    command: "xlr8 --bench typing",
    title: "Latencia tecla a píxel",
    description:
      "Inyecta 2,000 pulsaciones reales midiendo desde el evento de teclado hasta que present() entrega el frame en pantalla.",
    metrics: [
      {
        label: "Editor integrado (media)",
        value: "1.99 ms",
        budget: "Dentro de 1 refresco a 165 Hz",
        ratio: 25,
        note: "Resaltado léxico no bloqueante en hilo secundario"
      },
      {
        label: "Editor integrado (p99)",
        value: "4.01 ms",
        budget: "Meta < 6.06 ms",
        ratio: 50,
        note: "Sin esperas de disco ni bloqueos del hilo de interfaz"
      },
      {
        label: "Carga inicial de config.json",
        value: "0.48 ms",
        budget: "Meta < 5 ms",
        ratio: 10,
        note: "Lee rutas de entorno directo sin cargar shell32 innecesariamente"
      },
      {
        label: "Hot-reload de configuración",
        value: "35 ms",
        budget: "Meta < 100 ms (incluye 25 ms debounce)",
        ratio: 35,
        note: "Cambios sin efecto real no disparan ningún frame"
      }
    ]
  },
  {
    id: "session",
    command: "xlr8 --bench session",
    title: "Persistencia de sesiones y escáner",
    description:
      "Restaura 10 pestañas con 5,000 líneas cada una mientras guarda snapshots cada segundo durante un volcado pesado.",
    metrics: [
      {
        label: "Snapshot incremental (100 líneas)",
        value: "2.53 ms",
        budget: "Meta < 5 ms",
        ratio: 50,
        note: "Ejecutado fuera del hilo UI en el hilo session-store"
      },
      {
        label: "Bloqueo máximo de Term",
        value: "1.81 ms",
        budget: "Meta < 2 ms",
        ratio: 90,
        note: "Copia en búfer reutilizado sin alojar memoria bajo lock"
      },
      {
        label: "Frame p99 guardando sesión",
        value: "2.55 ms",
        budget: "Meta < 8 ms (34,601 frames)",
        ratio: 32,
        note: "La fluidez de 165 Hz no cae mientras se guarda"
      },
      {
        label: "Peso del binario release",
        value: "13.8 MB",
        budget: "Binario nativo con LTO y strip",
        ratio: 14,
        note: "Incluye ~200 gramáticas y soporte de navegador nativo opcional"
      }
    ]
  }
]

export interface CrateEntry {
  name: string
  version: string
  layer: "Render GPU" | "Terminal & PTY" | "Archivos & Diff" | "Sistema & UX"
  role: string
  url: string
}

export const RUST_CRATES: CrateEntry[] = [
  {
    name: "wgpu",
    version: "25",
    layer: "Render GPU",
    role: "Motor gráfico Vulkan / DX12 / Metal. Dibuja glifos, bloques y el toolkit SDF instanciado en un solo pase.",
    url: "https://crates.io/crates/wgpu"
  },
  {
    name: "winit",
    version: "0.30",
    layer: "Sistema & UX",
    role: "Ventana nativa, bucle de eventos sin polling y teclado completo (protocolo Kitty + win32-input-mode).",
    url: "https://crates.io/crates/winit"
  },
  {
    name: "alacritty_terminal",
    version: "0.26",
    layer: "Terminal & PTY",
    role: "Parser VT probado en batalla y grilla de celdas compartida sin duplicación con los bloques.",
    url: "https://crates.io/crates/alacritty_terminal"
  },
  {
    name: "cosmic-text + swash",
    version: "0.14",
    layer: "Render GPU",
    role: "Shaping tipográfico, fallback de Nerd Fonts, caracteres CJK y rasterización de alta nitidez.",
    url: "https://crates.io/crates/cosmic-text"
  },
  {
    name: "etagere",
    version: "0.2",
    layer: "Render GPU",
    role: "Empaquetado compacto del atlas de glifos y logos vectoriales en textura de GPU.",
    url: "https://crates.io/crates/etagere"
  },
  {
    name: "portable-pty",
    version: "0.9",
    layer: "Terminal & PTY",
    role: "Abstracción multiplataforma sobre ConPTY en Windows y PTY Unix en Linux y macOS.",
    url: "https://crates.io/crates/portable-pty"
  },
  {
    name: "syntect + two-face",
    version: "5.3",
    layer: "Archivos & Diff",
    role: "Resaltado de sintaxis puro en Rust con cerca de 200 gramáticas para el visor de archivos.",
    url: "https://crates.io/crates/syntect"
  },
  {
    name: "similar + ignore",
    version: "3.2",
    layer: "Archivos & Diff",
    role: "Cálculo de diffs por palabra/línea y recorrido de repositorios respetando .gitignore.",
    url: "https://crates.io/crates/similar"
  },
  {
    name: "wry",
    version: "0.57",
    layer: "Sistema & UX",
    role: "Navegador integrado opcional sobre WebView2, WKWebView o WebKitGTK del sistema.",
    url: "https://crates.io/crates/wry"
  },
  {
    name: "notify + schemars",
    version: "8.2",
    layer: "Sistema & UX",
    role: "Hot-reload instantáneo de config.json y temas, con JSON Schema para autocompletado.",
    url: "https://crates.io/crates/notify"
  },
  {
    name: "memchr",
    version: "2.8",
    layer: "Terminal & PTY",
    role: "Escaneo SIMD de marcas OSC 133/633/7 y puertos locales en lecturas de 64 KB.",
    url: "https://crates.io/crates/memchr"
  },
  {
    name: "arboard + rfd",
    version: "3.7",
    layer: "Sistema & UX",
    role: "Portapapeles multiplataforma y diálogos nativos de archivo sin dependencias pesadas.",
    url: "https://crates.io/crates/arboard"
  }
]

export const COMPARISON_ROWS = [
  {
    aspect: "Arquitectura",
    classic: "Terminal + editor + navegador + scripts separados",
    xlr8: "Una sola app nativa en Rust con paneles acoplables y flotantes"
  },
  {
    aspect: "Consumo en reposo",
    classic: "Apps Electron consumen cientos de MB y despiertan la CPU",
    xlr8: "0.0 ms de CPU en reposo y binario release de ~13.8 MB"
  },
  {
    aspect: "Comandos y salidas",
    classic: "Flujo plano difícil de copiar o navegar en salidas largas",
    xlr8: "Bloques navegables con estado, tiempo, copia rápida y scroll O(log N)"
  },
  {
    aspect: "Agentes de IA (CLI)",
    classic: "TUI cortados, sin Shift+Enter y sin visibilidad de uso",
    xlr8: "Arte TUI sin cortes, protocolo Kitty y vista Stats de tokens/costo local"
  },
  {
    aspect: "Privacidad y red",
    classic: "Cuentas obligatorias, telemetría o historial en la nube",
    xlr8: "100 % local, código MIT, sin cuentas ni llamadas ocultas a red"
  }
] as const
