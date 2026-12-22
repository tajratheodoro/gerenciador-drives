import { useEffect, useState, type FormEvent } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { AlertTriangle, CheckCircle2, ShieldCheck } from 'lucide-react'
import { size } from './size'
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

const stageLabels: Record<string, string> = {
  backup_verified: 'Backup verificado',
  copied_verified: 'Cópia verificada',
  originals_recycled: 'Originais na Lixeira',
  restored: 'Restaurado',
}

export default function Transfers() {
  const [source, setSource] = useState('')
  const [target, setTarget] = useState('')
  const [backup, setBackup] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [status, setStatus] = useState('')
  const [journals, setJournals] = useState<TransferManifest[]>([])

  async function refresh() {
    try {
      const items = await invoke<TransferManifest[]>('list_transfers')
      setJournals(items)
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

  return (
    <>
      <div className="title-row">
        <h1>Transferências</h1>
      </div>

      <p className="transfers-intro">
        Prepare um backup verificado com SHA-256 antes de transferir arquivos e pastas pessoais. Pastas gerenciadas por instaladores, Windows ou Steam não são movidas por este fluxo.
      </p>

      <form className="transfers-form" onSubmit={submit}>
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
            <ShieldCheck size={16} aria-hidden="true" />
            {busy ? 'Verificando backup…' : 'Preparar backup verificado'}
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
                  <strong>{stageLabels[item.stage] ?? item.stage}</strong>
                  <span>{size(item.totalBytes)}</span>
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
              </li>
            ))}
          </ul>
        </section>
      )}
    </>
  )
}
