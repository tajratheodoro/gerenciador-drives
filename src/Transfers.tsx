import { useEffect, useState, type FormEvent } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  AlertTriangle,
  CheckCircle2,
  Copy,
  RotateCcw,
  ShieldCheck,
  Trash2,
} from 'lucide-react'
import { size } from './size'
import {
  AsciiSpinner,
  BentoCorners,
  DotMatrixDisplay,
  ScrambleGlyph,
} from './ui/Primitives'
import './transfers.css'

export type TransferManifest = {
  id: string
  source: string
  target: string
  backup: string
  stage: string
  totalBytes: number
  fileCount: number
  createdSecs: number
  warnings: string[]
}

type TransferReport = {
  processed: number
  skipped: number
  bytes: number
  stage: string
  errors: string[]
}

const stageLabels: Record<string, string> = {
  backup_verified: 'Backup verificado',
  copied_verified: 'Cópia verificada',
  originals_recycled: 'Originais na Lixeira',
  originals_partial: 'Retirada parcial (originais preservados)',
  restored: 'Restaurado',
}

export default function Transfers() {
  const [source, setSource] = useState('')
  const [target, setTarget] = useState('')
  const [backup, setBackup] = useState('')
  const [restoreFolder, setRestoreFolder] = useState<Record<string, string>>({})
  const [confirmRecycle, setConfirmRecycle] = useState<string>()
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [status, setStatus] = useState('')
  const [journals, setJournals] = useState<TransferManifest[]>([])

  async function refresh() {
    try {
      const items = await invoke<TransferManifest[]>('list_transfers')
      if (Array.isArray(items) && items.every((i) => typeof i.stage === 'string')) {
        setJournals(items)
      }
    } catch {
      // Silencioso na abertura se ainda não houver diário.
    }
  }

  useEffect(() => {
    void refresh()
  }, [])

  async function submit(event: FormEvent) {
    event.preventDefault()
    if (busy) return
    setBusy(true)
    setError('')
    setStatus('')
    try {
      const selectionId = await invoke<string>('register_transfer_path', {
        path: source,
      })
      const targetId = await invoke<string>('register_transfer_path', {
        path: target,
      })
      const backupId = await invoke<string>('register_transfer_path', {
        path: backup,
      })
      const journalId = await invoke<string>('prepare_transfer', {
        selectionId,
        targetId,
        backupId,
      })
      setStatus(`Backup verificado com sucesso (diário ${journalId}).`)
      await refresh()
    } catch (reason) {
      setError(
        typeof reason === 'string'
          ? reason
          : 'Não foi possível preparar o backup verificado.',
      )
    } finally {
      setBusy(false)
    }
  }

  async function runCopy(id: string) {
    if (busy) return
    setBusy(true)
    setError('')
    setStatus('')
    try {
      const report = await invoke<TransferReport>('copy_verified', { id })
      setStatus(
        `Cópia verificada concluída: ${report.processed} ${report.processed === 1 ? 'arquivo publicado' : 'arquivos publicados'} (${size(report.bytes)}).`,
      )
      await refresh()
    } catch (reason) {
      setError(
        typeof reason === 'string'
          ? reason
          : 'Não foi possível concluir a cópia verificada.',
      )
    } finally {
      setBusy(false)
    }
  }

  async function runRecycleOriginals(id: string) {
    if (busy) return
    setBusy(true)
    setError('')
    setStatus('')
    try {
      const report = await invoke<TransferReport>('recycle_originals', { id })
      setConfirmRecycle(undefined)
      const detail =
        report.skipped > 0
          ? `${report.processed} enviados à Lixeira, ${report.skipped} ignorados (originais preservados).`
          : `${report.processed} ${report.processed === 1 ? 'original enviado' : 'originais enviados'} à Lixeira.`
      setStatus(detail)
      if (report.errors.length > 0) {
        setError(report.errors.join(' '))
      }
      await refresh()
    } catch (reason) {
      setConfirmRecycle(undefined)
      setError(
        typeof reason === 'string'
          ? reason
          : 'Não foi possível enviar os originais à Lixeira.',
      )
    } finally {
      setBusy(false)
    }
  }

  async function runRestore(id: string) {
    const path = (restoreFolder[id] ?? '').trim()
    if (busy || !path) return
    setBusy(true)
    setError('')
    setStatus('')
    try {
      const folderId = await invoke<string>('register_transfer_path', { path })
      const report = await invoke<TransferReport>('restore', { id, folderId })
      setStatus(
        `Backup restaurado: ${report.processed} ${report.processed === 1 ? 'arquivo conferido' : 'arquivos conferidos'} (${size(report.bytes)}).`,
      )
    } catch (reason) {
      setError(
        typeof reason === 'string'
          ? reason
          : 'Não foi possível restaurar o backup.',
      )
    } finally {
      setBusy(false)
    }
  }

  return (
    <>
      <div className="title-row">
        <h1>Transferências</h1>
        <ScrambleGlyph text="SHA-256" />
      </div>

      <p className="transfers-intro">
        Prepare um backup verificado com SHA-256 antes de transferir arquivos e pastas pessoais. Pastas gerenciadas por instaladores, Windows ou Steam não são movidas por este fluxo.
      </p>

      <form className="transfers-form bento-featured" onSubmit={submit}>
        <BentoCorners />
        <label className="transfers-field">
          <span>Pasta de origem</span>
          <input
            type="text"
            value={source}
            placeholder="Ex.: C:\Users\Nome\Fotos"
            onChange={(e) => setSource(e.target.value)}
            required
          />
        </label>
        <label className="transfers-field">
          <span>Pasta de destino</span>
          <input
            type="text"
            value={target}
            placeholder="Ex.: D:\Arquivos\Fotos"
            onChange={(e) => setTarget(e.target.value)}
            required
          />
        </label>
        <label className="transfers-field">
          <span>Pasta de backup (fora da origem e do destino)</span>
          <input
            type="text"
            value={backup}
            placeholder="Ex.: E:\BackupDrives"
            onChange={(e) => setBackup(e.target.value)}
            required
          />
        </label>
        <div className="transfers-actions">
          <button
            className="transfers-submit"
            type="submit"
            disabled={busy || !source.trim() || !target.trim() || !backup.trim()}
          >
            {busy ? (
              <AsciiSpinner />
            ) : (
              <ShieldCheck size={16} aria-hidden="true" />
            )}
            {busy ? 'Processando…' : 'Preparar backup verificado'}
          </button>
        </div>
      </form>

      {error && (
        <p role="alert" className="app-warning transfers-alert">
          {error}
        </p>
      )}
      {status && (
        <div className="transfers-status" role="status">
          <CheckCircle2 size={18} aria-hidden="true" />
          <span>{status}</span>
        </div>
      )}

      {journals.length > 0 && (
        <section className="transfers-journals" aria-labelledby="journals-title">
          <div className="list-heading">
            <h2 id="journals-title">
              Diários verificados <span>{journals.length}</span>
            </h2>
          </div>
          <ul className="transfers-list">
            {journals.map((item) => (
              <li key={item.id}>
                <div className="transfers-item-head">
                  <strong className="tech-badge">
                    {stageLabels[item.stage] ?? item.stage}
                  </strong>
                  <span>
                    <DotMatrixDisplay value={size(item.totalBytes)} size="sm" />
                  </span>
                </div>
                <small>
                  {item.id} · {item.fileCount}{' '}
                  {item.fileCount === 1 ? 'arquivo' : 'arquivos'}
                </small>
                <div className="transfers-paths">
                  <div>Origem: {item.source}</div>
                  <div>Destino: {item.target}</div>
                  <div>Backup: {item.backup}</div>
                </div>
                {item.warnings.map((warning, i) => (
                  <div key={i} className="transfers-warning">
                    <AlertTriangle size={14} aria-hidden="true" />
                    <span>{warning}</span>
                  </div>
                ))}

                <div className="transfers-item-actions">
                  {item.stage === 'backup_verified' && (
                    <button
                      className="refresh"
                      disabled={busy}
                      onClick={() => runCopy(item.id)}
                    >
                      <Copy size={15} aria-hidden="true" />
                      Copiar e verificar destino
                    </button>
                  )}
                  {item.stage === 'copied_verified' && (
                    <button
                      className="refresh"
                      disabled={busy}
                      onClick={() => setConfirmRecycle(item.id)}
                    >
                      <Trash2 size={15} aria-hidden="true" />
                      Enviar originais à Lixeira
                    </button>
                  )}
                </div>

                {confirmRecycle === item.id && (
                  <div
                    className="transfers-confirm"
                    role="region"
                    aria-label="Confirmar retirada dos originais"
                  >
                    <p>
                      Os arquivos serão conferidos novamente contra o manifesto e enviados individualmente à Lixeira. O backup será mantido.
                    </p>
                    <div className="transfers-item-actions">
                      <button
                        className="refresh"
                        disabled={busy}
                        onClick={() => setConfirmRecycle(undefined)}
                      >
                        Cancelar
                      </button>
                      <button
                        className="transfers-submit"
                        disabled={busy}
                        onClick={() => runRecycleOriginals(item.id)}
                      >
                        Confirmar retirada
                      </button>
                    </div>
                  </div>
                )}

                <div className="transfers-restore">
                  <input
                    type="text"
                    aria-label={`Pasta vazia para restaurar ${item.id}`}
                    placeholder="Pasta vazia para restaurar backup"
                    value={restoreFolder[item.id] ?? ''}
                    onChange={(e) =>
                      setRestoreFolder((prev) => ({
                        ...prev,
                        [item.id]: e.target.value,
                      }))
                    }
                  />
                  <button
                    className="refresh"
                    disabled={busy || !(restoreFolder[item.id] ?? '').trim()}
                    onClick={() => runRestore(item.id)}
                  >
                    <RotateCcw size={15} aria-hidden="true" />
                    Restaurar
                  </button>
                </div>
              </li>
            ))}
          </ul>
        </section>
      )}
    </>
  )
}
