import { useEffect, useState } from 'react'
import { invoke, isTauri } from '@tauri-apps/api/core'
import { HardDrive, RefreshCw, ChevronDown, Layers3 } from 'lucide-react'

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

function size(bytes: number) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB', 'PB']
  const index = Math.min(5, Math.floor(Math.log10(Math.max(1, bytes)) / 3))
  return (
    (bytes / 1000 ** index).toLocaleString('pt-BR', {
      maximumFractionDigits: 2,
    }) +
    ' ' +
    units[index]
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

export default function Disks() {
  const [items, setItems] = useState<Volume[]>([])
  const [selected, select] = useState('')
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
  }, [revision])

  const visible = items.filter((v) => !selected || selected === v.id)
  const available = visible.filter(readable)
  const total = available.reduce((sum, v) => sum + v.total, 0)
  const free = available.reduce((sum, v) => sum + v.free, 0)
  return (
    <>
      <div className="title-row">
        <h1>Discos</h1>
        <div className="actions">
          {updated && !error && <small>Atualizado às {updated}</small>}
          <button
            className="refresh"
            disabled={loading}
            onClick={() => refresh((n) => n + 1)}
          >
            <RefreshCw size={16} /> Atualizar
          </button>
        </div>
      </div>
      {error ? (
        <p role="alert">{error}</p>
      ) : loading ? (
        <p role="status">Consultando volumes…</p>
      ) : !items.length ? (
        <p role="status">Nenhum volume local encontrado.</p>
      ) : (
        <>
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
                    </>
                  ) : (
                    <p>Indisponível</p>
                  )}
                </article>
              )
            })}
          </div>
        </>
      )}
    </>
  )
}
