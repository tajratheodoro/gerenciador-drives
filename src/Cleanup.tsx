import { useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { AlertTriangle, Brush, Search } from 'lucide-react'
import { size } from './size'
import './cleanup.css'

export type CleanupCandidate = {
  id: string
  path: string
  reason: string
  category: string
  ageSeconds: number
  bytes: number
  eligible: boolean
  uncertain: boolean
}

function formatAge(seconds: number) {
  if (seconds < 3600) {
    const minutes = Math.max(1, Math.floor(seconds / 60))
    return `${minutes} min`
  }
  if (seconds < 86400) {
    const hours = Math.floor(seconds / 3600)
    return hours === 1 ? '1 hora' : `${hours} horas`
  }
  const days = Math.floor(seconds / 86400)
  return days === 1 ? '1 dia' : `${days} dias`
}

export default function Cleanup() {
  const [items, setItems] = useState<CleanupCandidate[]>()
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState('')
  const [selected, setSelected] = useState<Set<string>>(() => new Set())

  async function scan() {
    if (loading) return
    setLoading(true)
    setError('')
    setSelected(new Set())
    try {
      const result = await invoke<CleanupCandidate[]>('preview_cleanup')
      setItems(result)
    } catch (reason) {
      setError(
        typeof reason === 'string'
          ? reason
          : 'Não foi possível concluir a verificação rápida.',
      )
    } finally {
      setLoading(false)
    }
  }

  function toggle(id: string) {
    setSelected((previous) => {
      const next = new Set(previous)
      if (next.has(id)) next.delete(id)
      else next.add(id)
      return next
    })
  }

  const eligible = items?.filter((item) => item.eligible && !item.uncertain) ?? []
  const uncertain = items?.filter((item) => item.uncertain || !item.eligible) ?? []
  const selectedItems = eligible.filter((item) => selected.has(item.id))
  const selectedBytes = selectedItems.reduce((sum, item) => sum + item.bytes, 0)

  return (
    <>
      <div className="title-row">
        <h1>Limpeza</h1>
        <button className="refresh" disabled={loading} onClick={scan}>
          <Search size={16} aria-hidden="true" />
          {items ? 'Verificar novamente' : 'Verificação rápida'}
        </button>
      </div>

      <p className="cleanup-intro">
        Revisa temporários do usuário com mais de 7 dias e caches de disco de Edge e Chrome fechados. Nada é selecionado automaticamente nem removido sem confirmação.
      </p>

      {error && (
        <p role="alert" className="app-warning">
          {error}
        </p>
      )}

      {loading ? (
        <p role="status">Verificando temporários e caches…</p>
      ) : !items ? (
        <div className="cleanup-empty">
          <Brush size={28} aria-hidden="true" />
          <p>Execute a verificação rápida para revisar itens elegíveis e possíveis resíduos.</p>
        </div>
      ) : !items.length ? (
        <p role="status">Nenhum item elegível ou resíduo encontrado nesta verificação.</p>
      ) : (
        <>
          <div className="cleanup-summary" role="status" aria-live="polite">
            <span>
              {selectedItems.length} selecionado{selectedItems.length === 1 ? '' : 's'}
            </span>
            <strong>{size(selectedBytes)}</strong>
          </div>

          {eligible.length > 0 && (
            <section className="cleanup-section" aria-labelledby="cleanup-eligible-title">
              <div className="list-heading">
                <h2 id="cleanup-eligible-title">
                  Elegíveis para revisão <span>{eligible.length}</span>
                </h2>
              </div>
              <ul className="cleanup-list">
                {eligible.map((item) => (
                  <li key={item.id}>
                    <label className="cleanup-check">
                      <input
                        type="checkbox"
                        checked={selected.has(item.id)}
                        onChange={() => toggle(item.id)}
                        aria-label={`Selecionar ${item.path}`}
                      />
                      <span className="cleanup-body">
                        <strong>{item.category}</strong>
                        <span className="cleanup-path">{item.path}</span>
                        <small>
                          {item.reason} · Idade: {formatAge(item.ageSeconds)}
                        </small>
                      </span>
                      <span className="cleanup-size">{size(item.bytes)}</span>
                    </label>
                  </li>
                ))}
              </ul>
            </section>
          )}

          {uncertain.length > 0 && (
            <section className="cleanup-section" aria-labelledby="cleanup-uncertain-title">
              <div className="list-heading">
                <h2 id="cleanup-uncertain-title">
                  Resíduos incertos <span>{uncertain.length}</span>
                </h2>
              </div>
              <div className="app-warning cleanup-note" role="status">
                <AlertTriangle size={16} aria-hidden="true" />
                <span>
                  Estes itens exigem inspeção manual e não são selecionados para remoção automática.
                </span>
              </div>
              <ul className="cleanup-list">
                {uncertain.map((item) => (
                  <li key={item.id} className="cleanup-uncertain">
                    <div className="cleanup-body">
                      <strong>{item.category}</strong>
                      <span className="cleanup-path">{item.path}</span>
                      <small>
                        {item.reason} · Idade: {formatAge(item.ageSeconds)}
                      </small>
                    </div>
                    <span className="cleanup-size">{size(item.bytes)}</span>
                  </li>
                ))}
              </ul>
            </section>
          )}
        </>
      )}
    </>
  )
}
