import { useEffect, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { File, Folder, FolderOpen, CircleCheck } from 'lucide-react'
import { size } from './size'
import {
  AsciiSpinner,
  BentoCorners,
  DotMatrixBar,
  DotMatrixDisplay,
} from './ui/Primitives'
import './explorer.css'

type Props = {
  job: { id: string; mount: string }
  onClose: () => void
  onProgress?: (message: string) => void
}
type Status = {
  state: 'running' | 'done' | 'cancelled' | 'failed'
  processed: number
  elapsedSeconds: number
  remainingSeconds: number | null
  allocated: number
  logical: number
  skipped: number
  duplicates: number
  error: string | null
}
type Entry = { index: number; name: string }
type Page = {
  trail: Entry[]
  items: (Entry & {
    folder: boolean
    allocated: number
    logical: number
    path: string
  })[]
  total: number
}
const labels = {
  running: 'Analisando',
  done: 'Análise concluída',
  failed: 'Falha na análise',
  cancelled: 'Análise cancelada',
}
const count = (n: number) => n.toLocaleString('pt-BR')
function clock(seconds: number) {
  return [
    Math.floor(seconds / 3600),
    Math.floor(seconds / 60) % 60,
    seconds % 60,
  ]
    .map((value) => String(value).padStart(2, '0'))
    .join(':')
}

export default function Explorer(props: Props) {
  return <Analysis key={props.job.id} {...props} />
}

function Analysis({ job: { id, mount }, onClose, onProgress }: Props) {
  const [status, setStatus] = useState<Status>()
  const [pollError, setPollError] = useState('')
  const [cancelError, setCancelError] = useState('')
  const [cancelling, setCancelling] = useState(false)
  const state = status?.state ?? 'running'
  const running = state === 'running'
  const elapsed = clock(status?.elapsedSeconds ?? 0)
  const remaining =
    status?.remainingSeconds == null
      ? 'Calculando…'
      : '≈ ' + clock(status.remainingSeconds)
  const message = running
    ? 'Analisando ' +
      mount +
      (status
        ? ' · ' +
          count(status.processed) +
          ' itens · ' +
          elapsed +
          ' decorridos · ' +
          (status.remainingSeconds == null
            ? 'Calculando previsão…'
            : remaining + ' restantes')
        : '')
    : labels[state] + ' · ' + mount
  useEffect(() => {
    onProgress?.(message)
  }, [message, onProgress])

  useEffect(() => {
    let active = true
    let timer: number
    async function poll() {
      try {
        const result = await invoke<Status>('scan_status', { id })
        if (!active) return
        setStatus(result)
        setPollError('')
        if (result.state !== 'running') return
      } catch (error) {
        if (!active) return
        setPollError(
          'Não foi possível consultar a análise. Tentando novamente. ' +
            String(error),
        )
      }
      timer = window.setTimeout(poll, 500)
    }
    void poll()
    return () => {
      active = false
      window.clearTimeout(timer)
    }
  }, [id])

  async function cancel() {
    setCancelling(true)
    setCancelError('')
    try {
      await invoke('cancel_scan', { id })
    } catch (error) {
      setCancelError(String(error))
      setCancelling(false)
    }
  }

  return (
    <article className="explorer bento-featured">
      <BentoCorners />
      <div className="scan-tools">
        <h2 aria-live="polite">
          {state === 'done' && (
            <CircleCheck className="scan-complete" aria-hidden size={20} />
          )}
          {running && <AsciiSpinner />}
          {labels[state]} · {mount}
        </h2>
        {running ? (
          <button className="refresh" disabled={cancelling} onClick={cancel}>
            {cancelling ? 'Cancelando…' : 'Cancelar análise'}
          </button>
        ) : (
          <button className="refresh" onClick={onClose}>
            Fechar
          </button>
        )}
      </div>
      {pollError && <p role="alert">{pollError}</p>}
      {running && cancelError && <p role="alert">{cancelError}</p>}
      {status?.error && <p role="alert">{status.error}</p>}
      {status && (
        <>
          <dl className="scan-summary">
            <div>
              <dt>Itens processados</dt>
              <dd>
                <DotMatrixDisplay
                  value={count(status.processed)}
                  size="md"
                  pulse={running}
                />
              </dd>
            </div>
            <div>
              <dt>Tempo decorrido</dt>
              <dd>
                <DotMatrixDisplay value={elapsed} size="md" />
              </dd>
            </div>
            {running ? (
              <div title="Estimativa aproximada pelo espaço já contabilizado e ritmo médio. Pode variar de acordo com os arquivos.">
                <dt>Tempo restante estimado</dt>
                <dd>
                  <DotMatrixDisplay value={remaining} size="md" />
                </dd>
              </div>
            ) : (
              state === 'done' && (
                <>
                  <div>
                    <dt>Espaço alocado</dt>
                    <dd>
                      {state === 'done' ? (
                        <DotMatrixDisplay
                          value={size(status.allocated)}
                          size="md"
                        />
                      ) : (
                        '—'
                      )}
                    </dd>
                  </div>
                  <div>
                    <dt>Tamanho lógico</dt>
                    <dd>
                      {state === 'done' ? (
                        <DotMatrixDisplay
                          value={size(status.logical)}
                          size="md"
                        />
                      ) : (
                        '—'
                      )}
                    </dd>
                  </div>
                </>
              )
            )}
          </dl>
          {status.skipped > 0 && (
            <p>
              Acesso parcial. Itens ignorados ou inacessíveis (
              {count(status.skipped)}) podem afetar os totais.
            </p>
          )}
          {status.duplicates > 0 && (
            <p>
              Vínculos adicionais ignorados para evitar contagem dupla (
              {count(status.duplicates)}).
            </p>
          )}
        </>
      )}
      {state === 'done' && <Results id={id} />}
    </article>
  )
}

const pageSize = 50
function Results({ id }: { id: string }) {
  const [query, setQuery] = useState({ folder: 0, largest: false, offset: 0 })
  const { largest, offset } = query
  const [page, setPage] = useState<Page>()
  const [error, setError] = useState('')
  const [revealError, setRevealError] = useState('')
  function navigate(next: typeof query) {
    setPage(undefined)
    setError('')
    setRevealError('')
    setQuery(next)
  }
  useEffect(() => {
    let active = true
    invoke<Page>('scan_page', { id, ...query }).then(
      (result) => {
        if (active) setPage(result)
      },
      (reason) => {
        if (active) setError(String(reason))
      },
    )
    return () => {
      active = false
    }
  }, [id, query])

  async function reveal(index: number) {
    setRevealError('')
    try {
      await invoke('reveal_item', { id, index })
    } catch (reason) {
      setRevealError(String(reason))
    }
  }

  return (
    <>
      <div className="scan-tools">
        <button
          aria-pressed={!largest}
          onClick={() => navigate({ folder: 0, largest: false, offset: 0 })}
        >
          Por pasta
        </button>
        <button
          aria-pressed={largest}
          onClick={() => navigate({ folder: 0, largest: true, offset: 0 })}
        >
          Maiores arquivos
        </button>
      </div>
      {largest && <p>Até 50 arquivos com mais espaço alocado no volume.</p>}
      {error ? (
        <p role="alert">
          {error}{' '}
          <button onClick={() => navigate({ ...query })}>
            Tentar novamente
          </button>
        </p>
      ) : !page ? (
        <p role="status" className="status-line">
          <AsciiSpinner /> Carregando…
        </p>
      ) : (
        <>
          {!largest && (
            <nav className="scan-trail" aria-label="Caminho da pasta">
              {page.trail.map(({ index, name }, i) => (
                <button
                  key={index}
                  aria-current={
                    i === page.trail.length - 1 ? 'location' : undefined
                  }
                  onClick={() =>
                    navigate({ folder: index, largest: false, offset: 0 })
                  }
                >
                  {name}
                </button>
              ))}
            </nav>
          )}
          {revealError && <p role="alert">{revealError}</p>}
          {!page.items.length && <p>Nenhum item encontrado.</p>}
          <ul className="scan-list">
            {page.items.map((item) => (
              <li key={item.index}>
                <div title={item.path}>
                  {item.folder ? (
                    <button
                      onClick={() =>
                        navigate({
                          folder: item.index,
                          largest: false,
                          offset: 0,
                        })
                      }
                    >
                      <Folder size={18} />
                      <bdi>{item.name}</bdi>
                    </button>
                  ) : (
                    <strong>
                      <File size={18} />
                      <bdi>{item.name}</bdi>
                    </strong>
                  )}
                  {largest && <small>{item.path}</small>}
                </div>
                <div className="scan-item-metrics">
                  <DotMatrixBar
                    percent={
                      (100 * item.allocated) /
                      Math.max(1, page.items[0].allocated)
                    }
                    columns={18}
                    rows={1}
                    compact
                    className="scan-meter"
                    title="Espaço relativo ao maior item da página"
                  />
                  <span className="scan-alloc">{size(item.allocated)} alocados</span>
                  <small>{size(item.logical)} de tamanho lógico</small>
                </div>
                <button
                  aria-label={'Mostrar no Explorador · ' + item.name}
                  title="Mostrar no Explorador"
                  onClick={() => reveal(item.index)}
                >
                  <FolderOpen size={19} />
                </button>
              </li>
            ))}
          </ul>
          {page.total > pageSize && (
            <div className="scan-tools">
              <button
                disabled={!offset}
                onClick={() =>
                  navigate({ ...query, offset: offset - pageSize })
                }
              >
                Anterior
              </button>
              <small>
                {count(offset + 1)}–
                {count(Math.min(page.total, offset + pageSize))} de{' '}
                {count(page.total)}
              </small>
              <button
                disabled={offset + pageSize >= page.total}
                onClick={() =>
                  navigate({ ...query, offset: offset + pageSize })
                }
              >
                Próxima
              </button>
            </div>
          )}
        </>
      )}
    </>
  )
}
