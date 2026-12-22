import { useEffect, useRef, useState } from 'react'
import { invoke, isTauri } from '@tauri-apps/api/core'
import {
  HardDrive,
  RefreshCw,
  ChevronDown,
  Layers3,
  ScanSearch,
} from 'lucide-react'
import Explorer from './Explorer'
import { size } from './size'

type Volume = {
  id: string
  mount: string
  label: string
  total: number | null
  free: number | null
}

function readable(v: Volume): v is Volume & { total: number; free: number } {
  return (
    v.total !== null &&
    v.total > 0 &&
    v.free !== null &&
    v.free >= 0 &&
    v.free <= v.total
  )
}

// Ilustração fixa. As únicas escalas de uso são as barras rotuladas.
function Landscape() {
  return (
    <svg
      className="landscape"
      viewBox="0 0 540 180"
      preserveAspectRatio="none"
      aria-hidden
    >
      {Array.from({ length: 27 }, (_, row) => {
        const y = 123 + row * 3
        return (
          <path
            key={row}
            d={`M0 ${y} C145 ${y + 40}, 165 ${-8 + row * 8}, 285 ${93 + row * 3} S440 ${-60 + row * 9}, 555 ${52 + row * 4}`}
            stroke="currentColor"
            opacity={1 - row / 31}
            strokeWidth="2.4"
            fill="none"
            strokeDasharray="0.1 6"
            strokeLinecap="round"
          />
        )
      })}
    </svg>
  )
}

export default function Disks({
  onProgress,
  selected: controlled,
  onSelect,
}: {
  onProgress?: (message: string) => void
  selected?: string
  onSelect?: React.Dispatch<React.SetStateAction<string>>
}) {
  const [job, setJob] = useState<{ id: string; mount: string }>()
  const [scanError, setScanError] = useState('')
  const [starting, setStarting] = useState('')
  const panel = useRef<HTMLDivElement>(null)
  const trigger = useRef<HTMLButtonElement | null>(null)
  useEffect(() => {
    if (job) {
      panel.current?.focus({ preventScroll: true })
      panel.current?.scrollIntoView?.({ block: 'start' })
    } else {
      trigger.current?.focus()
    }
  }, [job])

  async function analyze(volume: Volume, button: HTMLButtonElement) {
    trigger.current = button
    setStarting(volume.id)
    setScanError('')
    try {
      const id = await invoke<string>('start_scan', {
        volumeId: volume.id,
        expectedMount: volume.mount,
      })
      setJob({ id, mount: volume.mount })
    } catch (reason) {
      setScanError(String(reason))
    } finally {
      setStarting('')
    }
  }

  async function close() {
    if (!job) return
    try {
      await invoke('close_scan', { id: job.id })
      setScanError('')
      setJob(undefined)
      onProgress?.('')
    } catch (reason) {
      setScanError(String(reason))
    }
  }
  const [items, setItems] = useState<Volume[]>([])
  const [local, setLocal] = useState('')
  const selected=controlled ?? local
  const select=onSelect ?? setLocal
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState('')
  const [revision, refresh] = useState(0)
  const [updated, setUpdated] = useState('')

  useEffect(() => {
    let active = true
    async function read() {
      setLoading(true)
      setError('')
      try {
        if (!isTauri()) {
          setError('Abra a versão desktop para consultar os discos do Windows.')
          return
        }
        const volumes = await invoke<Volume[]>('list_volumes')
        if (!active) return
        setItems(volumes)
        select((previous) =>
          volumes.some((v) => v.id === previous) ? previous : '',
        )
        setUpdated(new Date().toLocaleTimeString('pt-BR'))
      } catch {
        if (active) {
          setItems([])
          select('')
          setError('Não foi possível consultar os discos. Tente atualizar.')
        }
      } finally {
        if (active) setLoading(false)
      }
    }
    void read()
    return () => {
      active = false
    }
  }, [revision,select])

  const visible = items.filter((v) => !selected || selected === v.id)
  const available = visible.filter(readable)
  const total = available.reduce((sum, v) => sum + v.total, 0)
  const free = available.reduce((sum, v) => sum + v.free, 0)
  return (
    <>
      <div className="title-row">
        <h1>Discos</h1>
        {!job && (
          <div className="actions">
            {updated && !error && <small>Atualizado às {updated}</small>}
            <button
              className="refresh"
              disabled={loading || !!starting || !!job}
              onClick={() => {
                setScanError('')
                refresh((n) => n + 1)
              }}
            >
              <RefreshCw size={16} /> Atualizar
            </button>
          </div>
        )}
      </div>
      {scanError && <p role="alert">{scanError}</p>}
      {job && (
        <div tabIndex={-1} ref={panel} className="scan-panel">
          <Explorer job={job} onClose={close} onProgress={onProgress} />
        </div>
      )}
      {error ? (
        <p role="alert">{error}</p>
      ) : loading ? (
        <p role="status">Consultando volumes…</p>
      ) : !items.length ? (
        <p role="status">Nenhum volume local encontrado.</p>
      ) : (
        <div hidden={!!job}>
          <div className="overview">
            <Landscape />
            <div className="eyebrow">
              <Layers3 size={17} /> Armazenamento{' '}
              {selected ? 'do volume' : 'total'}
            </div>
            <strong>{total ? size(total) : '—'}</strong>
            <div className="stats">
              <span>
                <i />
                {total ? size(total - free) : '—'} em uso
              </span>
              <span>
                <i />
                {total ? size(free) : '—'} livres
              </span>
            </div>
          </div>
          {available.length < visible.length && (
            <p role="status">
              O resumo inclui apenas volumes com capacidade disponível.
            </p>
          )}
          <div className="list-heading">
            <h2>
              Volumes <span>{visible.length}</span>
            </h2>
            <label className="filter">
              <select
                aria-label="Filtrar volumes"
                value={selected}
                onChange={(e) => select(e.target.value)}
              >
                <option value="">Todos os volumes</option>
                {items.map((v) => (
                  <option key={v.id} value={v.id}>
                    {v.mount}
                  </option>
                ))}
              </select>
              <ChevronDown size={16} />
            </label>
          </div>
          <div className="volumes">
            {visible.map((v) => {
              const percent = readable(v)
                ? Math.round(100 * (1 - v.free / v.total))
                : null
              return (
                <article key={v.id}>
                  <div className="disk-head">
                    <HardDrive aria-hidden size={22} />
                    <h3>{v.label}</h3>
                    <code>{v.mount}</code>
                  </div>
                  {readable(v) ? (
                    <>
                      <div className="usage">
                        <b>{percent}%</b> em uso
                      </div>
                      <div className="bar">
                        <div style={{ width: percent + '%' }} />
                      </div>
                      <div className="space">
                        <b>{size(v.free)} livres</b>
                        <span>de {size(v.total)}</span>
                      </div>
                      <button
                        className="analyze"
                        disabled={!!starting}
                        aria-label={'Analisar ' + v.mount}
                        onClick={(event) => analyze(v, event.currentTarget)}
                      >
                        <ScanSearch size={17} />
                        {starting === v.id ? 'Preparando…' : 'Analisar'}
                      </button>
                    </>
                  ) : (
                    <p>Indisponível</p>
                  )}
                </article>
              )
            })}
          </div>
        </div>
      )}
    </>
  )
}
