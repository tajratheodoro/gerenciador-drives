import { useEffect, useId, useState } from 'react'
import './primitives.css'

/**
 * Mapa 5x7 (ou 3x7 para pontuação estreita) para display LED Dot Matrix.
 * Cada linha é uma string de '.' (inativo) e '#' (ativo).
 */
const GLYPHS: Record<string, string[]> = {
  '0': ['.###.', '#...#', '#..##', '#.#.#', '##..#', '#...#', '.###.'],
  '1': ['..#..', '.##..', '..#..', '..#..', '..#..', '..#..', '.###.'],
  '2': ['.###.', '#...#', '....#', '.###.', '#....', '#....', '#####'],
  '3': ['.###.', '#...#', '....#', '..##.', '....#', '#...#', '.###.'],
  '4': ['...#.', '..##.', '.#.#.', '#..#.', '#####', '...#.', '...#.'],
  '5': ['#####', '#....', '####.', '....#', '....#', '#...#', '.###.'],
  '6': ['.###.', '#....', '####.', '#...#', '#...#', '#...#', '.###.'],
  '7': ['#####', '....#', '...#.', '..#..', '.#...', '.#...', '.#...'],
  '8': ['.###.', '#...#', '#...#', '.###.', '#...#', '#...#', '.###.'],
  '9': ['.###.', '#...#', '#...#', '.####', '....#', '...#.', '.##..'],
  B: ['####.', '#...#', '#...#', '####.', '#...#', '#...#', '####.'],
  K: ['#...#', '#..#.', '#.#..', '##...', '#.#..', '#..#.', '#...#'],
  M: ['#...#', '##.##', '#.#.#', '#...#', '#...#', '#...#', '#...#'],
  G: ['.###.', '#...#', '#....', '#.###', '#...#', '#...#', '.###.'],
  T: ['#####', '..#..', '..#..', '..#..', '..#..', '..#..', '..#..'],
  P: ['####.', '#...#', '#...#', '####.', '#....', '#....', '#....'],
  C: ['.###.', '#...#', '#....', '#....', '#....', '#...#', '.###.'],
  S: ['.###.', '#...#', '#....', '.###.', '....#', '#...#', '.###.'],
  '%': ['##..#', '##.#.', '..#..', '..#..', '.#...', '#.##.', '#..##'],
  '/': ['....#', '...#.', '...#.', '..#..', '.#...', '.#...', '#....'],
  '+': ['.....', '..#..', '..#..', '#####', '..#..', '..#..', '.....'],
  '-': ['.....', '.....', '.....', '#####', '.....', '.....', '.....'],
  '−': ['.....', '.....', '.....', '#####', '.....', '.....', '.....'],
  '—': ['.....', '.....', '.....', '#####', '.....', '.....', '.....'],
  '≈': ['.....', '.##.#', '#..#.', '.....', '.##.#', '#..#.', '.....'],
  ':': ['...', '.#.', '.#.', '...', '.#.', '.#.', '...'],
  '.': ['...', '...', '...', '...', '...', '.#.', '.#.'],
  ',': ['...', '...', '...', '...', '...', '.#.', '#..'],
  '°': ['###', '#.#', '###', '...', '...', '...', '...'],
  ' ': ['..', '..', '..', '..', '..', '..', '..'],
}

function canRenderAsMatrix(value: string): boolean {
  const trimmed = value.trim()
  if (!trimmed) return false
  for (const ch of trimmed.toUpperCase()) {
    if (!(ch in GLYPHS)) return false
  }
  return true
}

export function DotMatrixDisplay({
  value,
  size = 'md',
  pulse = false,
  className = '',
}: {
  value: string
  size?: 'sm' | 'md' | 'lg' | 'xl'
  pulse?: boolean
  className?: string
}) {
  const upper = value.toUpperCase()
  const matrixSupported = canRenderAsMatrix(value)

  if (!matrixSupported) {
    return (
      <span className={`dm-fallback dm-${size} ${className}`.trim()}>
        {value}
      </span>
    )
  }

  const pitch = 3.6
  const radius = 1.28
  const gapCols = 1
  const chars = Array.from(upper)

  let totalCols = 0
  chars.forEach((ch, idx) => {
    const glyph = GLYPHS[ch]
    const cols = glyph[0].length
    totalCols += cols + (idx < chars.length - 1 ? gapCols : 0)
  })

  const width = Math.max(1, totalCols * pitch)
  const height = 7 * pitch
  let cursorCol = 0

  return (
    <span
      className={`dm-display dm-${size} ${pulse ? 'dm-pulse' : ''} ${className}`.trim()}
    >
      <span className="sr-only">{value}</span>
      <svg
        className="dm-svg"
        viewBox={`0 0 ${width} ${height}`}
        aria-hidden="true"
        focusable="false"
      >
        {chars.map((ch, charIdx) => {
          const glyph = GLYPHS[ch]
          const cols = glyph[0].length
          const startCol = cursorCol
          cursorCol += cols + gapCols
          if (ch === ' ') return null

          const circles = []
          for (let r = 0; r < 7; r++) {
            const rowStr = glyph[r]
            for (let c = 0; c < cols; c++) {
              const active = rowStr[c] === '#'
              const colIndex = startCol + c
              circles.push(
                <circle
                  key={`${charIdx}-${r}-${c}`}
                  cx={(colIndex + 0.5) * pitch}
                  cy={(r + 0.5) * pitch}
                  r={radius}
                  className={active ? 'dm-dot-on' : 'dm-dot-off'}
                  style={
                    active
                      ? ({
                          '--dm-delay': `${Math.min(colIndex * 12, 220)}ms`,
                        } as React.CSSProperties)
                      : undefined
                  }
                />,
              )
            }
          }
          return <g key={charIdx}>{circles}</g>
        })}
      </svg>
    </span>
  )
}

/**
 * Barra de progresso / ocupação em matriz geométrica de pontos circulares uniformes.
 */
export function DotMatrixBar({
  percent,
  columns = 24,
  rows = 2,
  compact = false,
  className = '',
  title,
}: {
  percent: number
  columns?: number
  rows?: number
  compact?: boolean
  className?: string
  title?: string
}) {
  const clamped = Math.max(0, Math.min(100, percent))
  const activeCols =
    clamped <= 0 ? 0 : Math.max(1, Math.round((clamped / 100) * columns))
  const pitch = compact ? 5 : 6
  const radius = compact ? 1.65 : 2.05
  const width = columns * pitch
  const height = rows * pitch

  const dots = []
  for (let c = 0; c < columns; c++) {
    const lit = c < activeCols
    for (let r = 0; r < rows; r++) {
      dots.push(
        <circle
          key={`${c}-${r}`}
          cx={(c + 0.5) * pitch}
          cy={(r + 0.5) * pitch}
          r={radius}
          className={lit ? 'dm-bar-on' : 'dm-bar-off'}
        />,
      )
    }
  }

  return (
    <div
      className={`dm-bar ${compact ? 'dm-bar-compact' : ''} ${className}`.trim()}
      aria-hidden="true"
      title={title}
    >
      <svg
        viewBox={`0 0 ${width} ${height}`}
        preserveAspectRatio="xMidYMid meet"
        focusable="false"
      >
        {dots}
      </svg>
    </div>
  )
}

/**
 * Gráfico de telemetria em colunas verticais de pontos (estilo Heart rate / Training).
 */
export function DotMatrixChart({
  values,
  columns = 24,
  rows = 7,
  className = '',
}: {
  values: (number | null)[]
  columns?: number
  rows?: number
  className?: string
}) {
  const pitch = 6
  const radius = 1.9
  const width = columns * pitch
  const height = rows * pitch
  // Preserve the whole available history when there are more samples than columns.
  const tail =
    values.length > columns
      ? Array.from({ length: columns }, (_, index) =>
          values[Math.round((index * (values.length - 1)) / Math.max(1, columns - 1))],
        )
      : values
  const padCount = Math.max(0, columns - tail.length)

  const dots = []
  for (let c = 0; c < columns; c++) {
    const sample = c < padCount ? null : tail[c - padCount]
    const litRows =
      sample === null || Number.isNaN(sample)
        ? 0
        : sample <= 0
          ? 0
          : Math.max(1, Math.min(rows, Math.round((sample / 100) * rows)))
    for (let r = 0; r < rows; r++) {
      // r=0 topo, r=rows-1 base
      const fromBottom = rows - 1 - r
      const lit = fromBottom < litRows
      const isPeak = lit && fromBottom === litRows - 1
      dots.push(
        <circle
          key={`${c}-${r}`}
          cx={(c + 0.5) * pitch}
          cy={(r + 0.5) * pitch}
          r={isPeak ? radius * 1.08 : radius}
          className={
            isPeak ? 'dm-chart-peak' : lit ? 'dm-chart-on' : 'dm-chart-off'
          }
        />,
      )
    }
  }

  return (
    <div className={`dm-chart ${className}`.trim()} aria-hidden="true">
      <svg viewBox={`0 0 ${width} ${height}`} focusable="false">
        {dots}
      </svg>
    </div>
  )
}

/**
 * Textura Halftone / Dithering com variação progressiva de raio dos pontos.
 */
export function HalftoneField({
  variant = 'hero',
  className = '',
}: {
  variant?: 'hero' | 'center'
  className?: string
}) {
  const id = useId().replace(/:/g, '')
  const cols = variant === 'hero' ? 32 : 26
  const rows = variant === 'hero' ? 12 : 9
  const pitch = 12
  const width = cols * pitch
  const height = rows * pitch

  const circles = []
  for (let r = 0; r < rows; r++) {
    for (let c = 0; c < cols; c++) {
      const nx = c / Math.max(1, cols - 1)
      const ny = r / Math.max(1, rows - 1)
      let weight: number
      if (variant === 'hero') {
        const wave = Math.sin(nx * 5.2 + ny * 2.4) * 0.22
        weight = Math.max(0, Math.min(1, nx * 0.92 - ny * 0.28 + wave))
      } else {
        const dx = (nx - 0.5) * 2
        const dy = (ny - 0.5) * 2
        const dist = Math.sqrt(dx * dx + dy * dy)
        weight = Math.max(0, 1 - dist * 0.95)
      }
      if (weight < 0.12) continue
      const radius = 0.65 + weight * 2.35
      circles.push(
        <circle
          key={`${r}-${c}`}
          cx={(c + 0.5) * pitch}
          cy={(r + 0.5) * pitch}
          r={radius.toFixed(2)}
          opacity={(0.14 + weight * 0.68).toFixed(2)}
        />,
      )
    }
  }

  return (
    <svg
      className={`halftone-field halftone-${variant} ${className}`.trim()}
      viewBox={`0 0 ${width} ${height}`}
      preserveAspectRatio="xMaxYMid slice"
      aria-hidden="true"
      focusable="false"
      data-ht={id}
    >
      {circles}
    </svg>
  )
}

const BRAILLE_FRAMES = ['⠋', '⠙', '⠹', '⠸', '⠼', '⠴', '⠦', '⠧', '⠇', '⠏']

function prefersReducedMotion(): boolean {
  return (
    typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-reduced-motion: reduce)').matches
  )
}

/**
 * Loader monoespaçado em matriz Braille Unicode (ASCII / Glyph Matrix).
 */
export function AsciiSpinner({ className = '' }: { className?: string }) {
  const [frame, setFrame] = useState(0)

  useEffect(() => {
    if (prefersReducedMotion()) return
    const timer = window.setInterval(() => {
      setFrame((n) => (n + 1) % BRAILLE_FRAMES.length)
    }, 90)
    return () => window.clearInterval(timer)
  }, [])

  return (
    <span className={`ascii-spinner ${className}`.trim()} aria-hidden="true">
      {BRAILLE_FRAMES[frame]}
    </span>
  )
}

const SCRAMBLE_POOL = '01·+×#:'

/**
 * Micro-decoração visual de decodificação (2-3 frames) puramente aria-hidden,
 * usada em rótulos técnicos decorativos sem interferir em consultas de texto.
 */
export function ScrambleGlyph({ text }: { text: string }) {
  const [display, setDisplay] = useState(text)

  useEffect(() => {
    if (prefersReducedMotion()) {
      setDisplay(text)
      return
    }
    let step = 0
    const maxSteps = 3
    const timer = window.setInterval(() => {
      step += 1
      if (step >= maxSteps) {
        setDisplay(text)
        window.clearInterval(timer)
        return
      }
      const next = Array.from(text)
        .map((ch, idx) => {
          if (ch === ' ') return ' '
          if (idx < Math.floor((step / maxSteps) * text.length)) return ch
          return SCRAMBLE_POOL[(idx + step * 3) % SCRAMBLE_POOL.length]
        })
        .join('')
      setDisplay(next)
    }, 36)
    return () => window.clearInterval(timer)
  }, [text])

  return (
    <span className="tech-glyph" aria-hidden="true">
      {display}
    </span>
  )
}

/**
 * Marcadores técnicos de canto '+' para cards Bento de destaque.
 */
export function BentoCorners() {
  return (
    <span className="bento-corners" aria-hidden="true">
      <i className="bc-tl">+</i>
      <i className="bc-tr">+</i>
      <i className="bc-bl">+</i>
      <i className="bc-br">+</i>
    </span>
  )
}
