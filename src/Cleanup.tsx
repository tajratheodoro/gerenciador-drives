import { useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { AlertTriangle, Brush, CheckCircle2, Search, Trash2 } from 'lucide-react'
import { size } from './size'
import {
  AsciiSpinner,
  BentoCorners,
  DotMatrixDisplay,
  HalftoneField,
} from './ui/Primitives'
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

type RecycleReport = {
  sent: number
  skipped: number
  sentBytes: number
  freeDelta: number | null
  errors: string[]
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

function formatDelta(delta: number) {
  const sign = delta > 0 ? '+' : delta < 0 ? '−' : ''
  return `${sign}${size(Math.abs(delta))}`
}

export default function Cleanup() {
  const [items, setItems] = useState<CleanupCandidate[]>()
  const [loading, setLoading] = useState(false)
  const [confirming, setConfirming] = useState(false)
  const [recycling, setRecycling] = useState(false)
  const [report, setReport] = useState<RecycleReport>()
  const [error, setError] = useState('')
  const [selected, setSelected] = useState<Set<string>>(() => new Set())

  async function scan() {
    if (loading || recycling) return
    setLoading(true)
    setError('')
    setReport(undefined)
    setConfirming(false)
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
    if (recycling) return
    setConfirming(false)
    setSelected((previous) => {
      const next = new Set(previous)
      if (next.has(id)) next.delete(id)
      else next.add(id)
      return next
    })
  }

  async function confirmRecycle() {
    if (recycling || !selectedItems.length) return
    setRecycling(true)
    setError('')
    try {
      const ids = selectedItems.map((item) => item.id)
      const result = await invoke<RecycleReport>('recycle_selected', { ids })
      setReport(result)
      setConfirming(false)
      setSelected(new Set())
      setItems((previous) =>
        previous?.filter((item) => !ids.includes(item.id)),
      )
    } catch (reason) {
      setError(
        typeof reason === 'string'
          ? reason
          : 'Não foi possível enviar os itens à Lixeira.',
      )
    } finally {
      setRecycling(false)
    }
  }

  const eligible = items?.filter((item) => item.eligible && !item.uncertain) ?? []
  const uncertain = items?.filter((item) => item.uncertain || !item.eligible) ?? []
  const selectedItems = eligible.filter((item) => selected.has(item.id))
  const selectedBytes = selectedItems.reduce((sum, item) => sum + item.bytes, 0)

  return (
    <>
      <div className="title-row">
        <h1>Limpeza</h1>
        <button className="refresh" disabled={loading || recycling} onClick={scan}>
          <Search size={16} aria-hidden="true" />
          {items ? 'Verificar novamente' : 'Verificação rápida'}
        </button>
      </div>

      <p className="cleanup-intro">
        Revisa temporários do usuário com mais de 7 dias e caches de disco de Edge e Chrome fechados. Nada é selecionado automaticamente nem removido sem confirmação. Os itens vão apenas para a Lixeira.
      </p>

      {error && (
        <p role="alert" className="app-warning">
          {error}
        </p>
      )}

      {report && (
        <div className="cleanup-report" role="status">
          <CheckCircle2 size={18} aria-hidden="true" />
          <div>
            <strong>
              {report.sent} {report.sent === 1 ? 'item enviado' : 'itens enviados'} à Lixeira ({size(report.sentBytes)})
            </strong>
            <small>
              Ignorados: {report.skipped}
              {report.freeDelta !== null &&
                ` · Variação livre: ${formatDelta(report.freeDelta)}`}
            </small>
            {report.errors.map((message, i) => (
              <div key={i} className="cleanup-report-error">
                {message}
              </div>
            ))}
          </div>
        </div>
      )}

      {loading ? (
        <p role="status" className="status-line">
          <AsciiSpinner /> Verificando temporários e caches…
        </p>
      ) : !items ? (
        <div className="cleanup-empty bento-featured">
          <BentoCorners />
          <HalftoneField variant="center" />
          <Brush size={22} aria-hidden="true" />
          <p>Execute a verificação rápida para revisar itens elegíveis e possíveis resíduos.</p>
        </div>
      ) : !items.length ? (
        <p role="status">Nenhum item elegível ou resíduo encontrado nesta verificação.</p>
      ) : (
        <>
          <div
            className="cleanup-summary bento-featured"
            role="status"
            aria-live="polite"
          >
            <BentoCorners />
            <span className="tech-mono">
              {selectedItems.length} selecionado{selectedItems.length === 1 ? '' : 's'}
            </span>
            <div className="cleanup-summary-actions">
              <strong>
                <DotMatrixDisplay value={size(selectedBytes)} size="md" />
              </strong>
              <button
                className="refresh"
                disabled={!selectedItems.length || recycling || confirming}
                onClick={() => setConfirming(true)}
              >
                <Trash2 size={16} aria-hidden="true" />
                Enviar à Lixeira
              </button>
            </div>
          </div>

          {confirming && selectedItems.length > 0 && (
            <div className="cleanup-confirm" role="region" aria-label="Confirmar limpeza">
              <p>
                Enviar <strong>{selectedItems.length}</strong>{' '}
                {selectedItems.length === 1 ? 'item' : 'itens'} ({size(selectedBytes)}) à Lixeira do Windows? Nenhuma exclusão definitiva será realizada.
              </p>
              <div className="cleanup-confirm-actions">
                <button
                  className="refresh"
                  disabled={recycling}
                  onClick={() => setConfirming(false)}
                >
                  Cancelar
                </button>
                <button
                  className="cleanup-confirm-btn"
                  disabled={recycling}
                  onClick={confirmRecycle}
                >
                  {recycling ? 'Enviando…' : 'Confirmar envio à Lixeira'}
                </button>
              </div>
            </div>
          )}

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
                        disabled={recycling}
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
