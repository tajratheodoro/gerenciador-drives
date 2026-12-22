import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { Cpu, HardDrive, MemoryStick, Monitor as GpuIcon } from 'lucide-react'
import { size } from './size'
import './monitor.css'

export type DiskSample = {
  name: string
  activePercent: number | null
  readBytesPerSec: number | null
  writeBytesPerSec: number | null
  tempC: number | null
}

export type Snapshot = {
  timestampMs: number
  cpuPercent: number | null
  cpuTempC: number | null
  ramUsedBytes: number | null
  ramTotalBytes: number | null
  gpuPercent: number | null
  gpuTempC: number | null
  disks: DiskSample[]
}

export const SAMPLE_INTERVAL_MS = 2000
export const MAX_SAMPLES = 150 // 5 minutos a cada 2 segundos
const STALE_AFTER_MS = 6000

export function appendSample(history: Snapshot[], next: Snapshot): Snapshot[] {
  const updated = [...history, next]
  return updated.length > MAX_SAMPLES
    ? updated.slice(updated.length - MAX_SAMPLES)
    : updated
}

function formatPercent(value: number | null) {
  return value === null ? 'Indisponível' : `${value.toFixed(1).replace('.', ',')}%`
}

function formatTemp(value: number | null) {
  return value === null ? 'Indisponível' : `${Math.round(value)} °C`
}

function formatRate(value: number | null) {
  return value === null ? 'Indisponível' : `${size(value)}/s`
}

export default function Monitor({ active }: { active: boolean }) {
  const [history, setHistory] = useState<Snapshot[]>([])
  const [error, setError] = useState('')
  const [now, setNow] = useState(() => Date.now())

  useEffect(() => {
    if (!active) return
    let cancelled = false

    async function collect() {
      try {
        const snap = await invoke<Snapshot>('sample')
        if (cancelled) return
        setHistory((prev) => appendSample(prev, snap))
        setNow(Date.now())
        setError('')
      } catch (reason) {
        if (cancelled) return
        setError(
          typeof reason === 'string'
            ? reason
            : 'Não foi possível ler os sensores do sistema.',
        )
      }
    }

    void collect()
    const timer = window.setInterval(() => {
      void collect()
    }, SAMPLE_INTERVAL_MS)

    return () => {
      cancelled = true
      window.clearInterval(timer)
    }
  }, [active])

  const latest = history[history.length - 1]
  const stale = latest ? now - latest.timestampMs > STALE_AFTER_MS : false

  return (
    <>
      <div className="title-row">
        <h1>Monitor</h1>
        <small className="monitor-meta">
          {history.length} / {MAX_SAMPLES} amostras (5 min)
        </small>
      </div>

      <p className="monitor-intro">
        Coleta uso de CPU, memória RAM, GPU e discos a cada 2 segundos enquanto esta aba estiver aberta. Leituras ou temperaturas indisponíveis não são substituídas por zero.
      </p>

      {error && (
        <p role="alert" className="app-warning">
          {error}
        </p>
      )}

      {stale && (
        <p role="status" className="app-warning monitor-stale">
          Leitura desatualizada. Aguardando nova amostra dos sensores do Windows.
        </p>
      )}

      {!latest ? (
        <p role="status">Coletando primeira amostra de hardware…</p>
      ) : (
        <>
          <div className="monitor-grid">
            <article className="monitor-card">
              <div className="monitor-card-head">
                <Cpu size={18} aria-hidden="true" />
                <h2>CPU</h2>
              </div>
              <strong className="monitor-value">
                {formatPercent(latest.cpuPercent)}
              </strong>
              <small>Temperatura: {formatTemp(latest.cpuTempC)}</small>
            </article>

            <article className="monitor-card">
              <div className="monitor-card-head">
                <MemoryStick size={18} aria-hidden="true" />
                <h2>RAM</h2>
              </div>
              <strong className="monitor-value">
                {latest.ramUsedBytes !== null && latest.ramTotalBytes !== null
                  ? `${size(latest.ramUsedBytes)} / ${size(latest.ramTotalBytes)}`
                  : 'Indisponível'}
              </strong>
              <small>Memória física em uso</small>
            </article>

            <article className="monitor-card">
              <div className="monitor-card-head">
                <GpuIcon size={18} aria-hidden="true" />
                <h2>GPU</h2>
              </div>
              <strong className="monitor-value">
                {formatPercent(latest.gpuPercent)}
              </strong>
              <small>Temperatura: {formatTemp(latest.gpuTempC)}</small>
            </article>
          </div>

          <section className="monitor-disks" aria-labelledby="monitor-disks-title">
            <div className="list-heading">
              <h2 id="monitor-disks-title">
                Discos <span>{latest.disks.length}</span>
              </h2>
            </div>
            {latest.disks.length === 0 ? (
              <p role="status">Nenhum disco identificado nesta leitura.</p>
            ) : (
              <ul className="monitor-disk-list">
                {latest.disks.map((disk) => (
                  <li key={disk.name}>
                    <div className="monitor-disk-name">
                      <HardDrive size={16} aria-hidden="true" />
                      <strong>{disk.name}</strong>
                    </div>
                    <span>Atividade: {formatPercent(disk.activePercent)}</span>
                    <span>Leitura: {formatRate(disk.readBytesPerSec)}</span>
                    <span>Escrita: {formatRate(disk.writeBytesPerSec)}</span>
                    <span>Temp.: {formatTemp(disk.tempC)}</span>
                  </li>
                ))}
              </ul>
            )}
          </section>
        </>
      )}
    </>
  )
}
