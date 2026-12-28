import { useLayoutEffect, useState, type KeyboardEvent } from 'react'
import {
  Activity,
  ArrowRightLeft,
  Brush,
  HardDrive,
  LayoutGrid,
  Moon,
  Sun,
} from 'lucide-react'
import Disks from './Disks'
import Apps from './Apps'
import Cleanup from './Cleanup'
import Transfers from './Transfers'
import Monitor from './Monitor'
import { AsciiSpinner, ScrambleGlyph } from './ui/Primitives'

const tabs = [
  { name: 'Discos', icon: HardDrive },
  { name: 'Aplicativos', icon: LayoutGrid },
  { name: 'Limpeza', icon: Brush },
  { name: 'Transferências', icon: ArrowRightLeft },
  { name: 'Monitor', icon: Activity },
]

const themeKey = 'drives.theme'

function readTheme() {
  try {
    return localStorage.getItem(themeKey) === 'light' ? 'light' : 'dark'
  } catch {
    return 'dark'
  }
}

export default function App() {
  const [active, setActive] = useState(0)
  const [selected,select] = useState('')
  const [progress, setProgress] = useState('')
  const [theme, setTheme] = useState(readTheme)
  const themeLabel = theme === 'dark' ? 'Usar tema claro' : 'Usar tema escuro'
  const ThemeIcon = theme === 'dark' ? Sun : Moon

  useLayoutEffect(() => {
    document.documentElement.dataset.theme = theme
    try {
      localStorage.setItem(themeKey, theme)
    } catch {
      // O tema continua disponível nesta sessão se o armazenamento estiver bloqueado.
    }
  }, [theme])

  function navigate(event: KeyboardEvent<HTMLButtonElement>, index: number) {
    let next: number
    switch (event.key) {
      case 'ArrowRight':
        next = (index + 1) % tabs.length
        break
      case 'ArrowLeft':
        next = (index + tabs.length - 1) % tabs.length
        break
      case 'Home':
        next = 0
        break
      case 'End':
        next = tabs.length - 1
        break
      default:
        return
    }
    event.preventDefault()
    setActive(next)
    document.getElementById(`tab-${next}`)?.focus()
  }

  return (
    <div className="app-shell">
      <header className="app-header">
        <div className="brand">
          <span className="brand-mark" aria-hidden="true">
            <HardDrive size={19} />
          </span>
          <div className="brand-meta">
            <span>Drives</span>
            <ScrambleGlyph text="SYS // v1.0" />
          </div>
        </div>
        <div className="tabs" role="tablist" aria-label="Seções">
          {tabs.map(({ name, icon: Icon }, index) => (
            <button
              key={name}
              id={`tab-${index}`}
              className="tab"
              role="tab"
              type="button"
              title={name}
              aria-label={name}
              aria-selected={active === index}
              aria-controls={`panel-${index}`}
              tabIndex={active === index ? 0 : -1}
              onClick={() => setActive(index)}
              onKeyDown={(event) => navigate(event, index)}
            >
              <Icon size={20} aria-hidden="true" />
              {active === index && <span className="tab-label">{name}</span>}
            </button>
          ))}
        </div>
        <button
          className="theme-toggle"
          type="button"
          title={themeLabel}
          aria-label={themeLabel}
          onClick={() => setTheme(theme === 'dark' ? 'light' : 'dark')}
        >
          <ThemeIcon size={20} aria-hidden="true" />
        </button>
      </header>
      <main className="app-main">
        {active !== 0 && progress && (
          <button
            className="scan-banner"
            onClick={() => {
              setActive(0)
              document.getElementById('tab-0')?.focus()
            }}
          >
            <AsciiSpinner />
            <HardDrive size={16} aria-hidden="true" /> {progress} · Ver análise
          </button>
        )}
        {tabs.map(({ name }, index) => (
          <section
            key={name}
            id={`panel-${index}`}
            className="tab-panel"
            role="tabpanel"
            aria-labelledby={`tab-${index}`}
            hidden={active !== index}
            tabIndex={0}
          >
            {index === 0 ? (
              <Disks onProgress={setProgress} selected={selected} onSelect={select}/>
            ) : index === 1 ? (
              <Apps active={active===1} selected={selected} onSelect={select}/>
            ) : index === 2 ? (
              <Cleanup />
            ) : index === 3 ? (
              <Transfers />
            ) : index === 4 ? (
              <Monitor active={active === 4} />
            ) : (
              <div className="placeholder">
                <h1>{name}</h1>
                <p>Esta seção está em desenvolvimento.</p>
              </div>
            )}
          </section>
        ))}
      </main>
    </div>
  )
}
