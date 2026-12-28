import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { Cpu, HardDrive, MemoryStick, Monitor as GpuIcon } from 'lucide-react'
import { size } from './size'
import {
  AsciiSpinner,
  BentoCorners,
  DotMatrixBar,
  DotMatrixChart,
  DotMatrixDisplay,
} from './ui/Primitives'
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
  const cpuSeries = history.map((s) => s.cpuPercent)
  const ramSeries = history.map((s) =>
    s.ramUsedBytes !== null && s.ramTotalBytes && s.ramTotalBytes > 0
      ? (s.ramUsedBytes / s.ramTotalBytes) * 100
      : null,
  )
  const gpuSeries = history.map((s) => s.gpuPercent)

  return (
    <>
      <div className="title-row">
        <h1>Monitor</h1>
        <small className="monitor-meta">
          {active && <AsciiSpinner />} {history.length} / {MAX_SAMPLES} amostras (5 min)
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
        <p role="status" className="status-line">
          <AsciiSpinner /> Coletando primeira amostra de hardware…
        </p>
      ) : (
        <>
          <div className="monitor-grid">
            <article className="monitor-card bento-featured">
              <BentoCorners />
              <div className="monitor-card-head">
                <Cpu size={17} aria-hidden="true" />
                <h2>CPU</h2>
                <span className="tech-glyph" aria-hidden="true">
                  2.0S
                </span>
              </div>
              <strong className="monitor-value">
                <DotMatrixDisplay
                  value={formatPercent(latest.cpuPercent)}
                  size="lg"
                />
              </strong>
              <DotMatrixChart values={cpuSeries} columns={22} rows={6} />
              <small>Temperatura: {formatTemp(latest.cpuTempC)}</small>
            </article>

            <article className="monitor-card bento-featured">
              <BentoCorners />
              <div className="monitor-card-head">
                <MemoryStick size={17} aria-hidden="true" />
                <h2>RAM</h2>
                <span className="tech-glyph" aria-hidden="true">
                  MEM
                </span>
              </div>
              <strong className="monitor-value">
                <DotMatrixDisplay
                  value={
                    latest.ramUsedBytes !== null &&
                    latest.ramTotalBytes !== null
                      ? `${size(latest.ramUsedBytes)} / ${size(latest.ramTotalBytes)}`
                      : 'Indisponível'
                  }
                  size="md"
                />
              </strong>
              <DotMatrixChart values={ramSeries} columns={22} rows={6} />
              <small>Memória física em uso</small>
            </article>

            <article className="monitor-card bento-featured">
              <BentoCorners />
              <div className="monitor-card-head">
                <GpuIcon size={17} aria-hidden="true" />
                <h2>GPU</h2>
                <span className="tech-glyph" aria-hidden="true">
                  GFX
                </span>
              </div>
              <strong className="monitor-value">
                <DotMatrixDisplay
                  value={formatPercent(latest.gpuPercent)}
                  size="lg"
                />
              </strong>
              <DotMatrixChart values={gpuSeries} columns={22} rows={6} />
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
                      <HardDrive size={15} aria-hidden="true" />
                      <strong>{disk.name}</strong>
                      <DotMatrixBar
                        percent={disk.activePercent ?? 0}
                        columns={12}
                        rows={1}
                        compact
                        className="monitor-disk-bar"
                      />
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
