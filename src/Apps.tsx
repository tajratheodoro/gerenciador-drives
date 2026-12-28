import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  Gamepad2,
  Package,
  RefreshCw,
  Search,
} from 'lucide-react'
import { size } from './size'
import { AsciiSpinner } from './ui/Primitives'
import './apps.css'

type AppEntry = {
  id: string
  name: string
  source: 'Registro' | 'Steam' | 'AppX'
  game: boolean
  version: string | null
  paths: string[]
  volumeIds: string[]
  bytes: number | null
  icon: string | null
  sizeSource: string | null
}
type Inventory = {
  entries: AppEntry[]
  warnings: string[]
  volumes: { id: string; mount: string }[]
}
type Props = {
  active: boolean
  selected: string
  onSelect: (id: string) => void
}
type Measurement = { bytes: number; skipped: number }
type LaunchStatus = { launched: boolean; mode: string; message: string }

function FolderSize({ result }: { result: Measurement }) {
  const { bytes, skipped } = result
  return (
    <div role="status">
      <strong>{size(bytes)}</strong>
      <small>
        {skipped === 0
          ? 'Pasta medida'
          : 'Pasta parcial · ' +
            skipped +
            (skipped === 1 ? ' item ignorado' : ' itens ignorados')}
      </small>
    </div>
  )
}

const pageSize = 25
function normalize(value: string) {
  return value.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().trim()
}

function AppIcon({ entry }: { entry: AppEntry }) {
  const [failed, setFailed] = useState(false)
  const Icon = entry.game ? Gamepad2 : Package
  return (
    <span className="app-icon" aria-hidden="true">
      {entry.icon &&
      /^data:image\/(png|jpeg|webp|x-icon);base64,/i.test(entry.icon) &&
      !failed ? (
        <img alt="" src={entry.icon} onError={() => setFailed(true)} />
      ) : (
        <Icon size={22} />
      )}
    </span>
  )
}

export default function Apps({ active, selected, onSelect }: Props) {
  const [data, setData] = useState<Inventory>()
  const [error, setError] = useState(false)
  const [query, setQuery] = useState('')
  const [type, setType] = useState('')
  const [unknown, setUnknown] = useState(false)
  const [page, setPage] = useState(0)
  const loading = useRef(false)
  const [measurements, setMeasurements] = useState(
    new Map<string, Measurement>(),
  )
  const [measuring, setMeasuring] = useState<AppEntry>()
  const [cancelling, setCancelling] = useState(false)
  const [measureError, setMeasureError] = useState('')
  const [confirmUninstall, setConfirmUninstall] = useState<AppEntry>()
  const [uninstalling, setUninstalling] = useState(false)
  const [uninstallStatus, setUninstallStatus] = useState<LaunchStatus>()
  const [uninstallError, setUninstallError] = useState('')

  async function runUninstall(entry: AppEntry) {
    if (uninstalling) return
    setUninstalling(true)
    setUninstallError('')
    setUninstallStatus(undefined)
    try {
      const status = await invoke<LaunchStatus>('uninstall', {
        appId: entry.id,
      })
      setUninstallStatus(status)
      setConfirmUninstall(undefined)
    } catch (reason) {
      setUninstallError(
        entry.name +
          ' · ' +
          (typeof reason === 'string'
            ? reason
            : 'Não foi possível iniciar a desinstalação.'),
      )
      setConfirmUninstall(undefined)
    } finally {
      setUninstalling(false)
    }
  }

  async function measure(entry: AppEntry) {
    if (measuring) return
    setMeasuring(entry)
    setMeasureError('')
    try {
      const result = await invoke<Measurement>('measure_app', { id: entry.id })
      setMeasurements((previous) => new Map(previous).set(entry.id, result))
    } catch (reason) {
      setMeasureError(
        entry.name +
          ' · ' +
          (typeof reason === 'string'
            ? reason
            : 'Não foi possível medir a pasta.'),
      )
    } finally {
      setMeasuring(undefined)
    }
  }

  async function cancel() {
    if (!measuring || cancelling) return
    setCancelling(true)
    try {
      await invoke('cancel_measure', { id: measuring.id })
    } catch {
      setMeasureError('Não foi possível solicitar o cancelamento.')
    } finally {
      setCancelling(false)
    }
  }

  useEffect(() => {
    if (!active || data || error || loading.current) return
    loading.current = true
    invoke<Inventory>('list_apps')
      .then(setData)
      .catch(() => setError(true))
      .finally(() => {
        loading.current = false
      })
  }, [active, data, error])

  useEffect(() => {
    setPage(0)
    setUnknown(false)
  }, [selected])

  const volume = unknown ? 'unknown' : selected
  const term = normalize(query)
  const results =
    data?.entries.filter((entry) => {
      if (
        unknown
          ? entry.volumeIds.length > 0
          : selected && !entry.volumeIds.includes(selected)
      )
        return false
      if ((type === 'games' && !entry.game) || (type === 'apps' && entry.game))
        return false
      return !term || normalize(entry.name).includes(term)
    }) ?? []
  const pages = Math.ceil(results.length / pageSize)
  const start = page * pageSize
  return (
    <>
      <div className="title-row">
        <h1>Aplicativos</h1>
        <button
          className="refresh"
          disabled={(!data && !error) || !!measuring || cancelling}
          onClick={() => {
            setMeasureError('')
            setUninstallError('')
            setUninstallStatus(undefined)
            setConfirmUninstall(undefined)
            setMeasurements(new Map())
            setPage(0)
            setError(false)
            setData(undefined)
          }}
        >
          <RefreshCw size={16} />
          Atualizar
        </button>
      </div>
      {error ? (
        <p role="alert">
          Não foi possível consultar os aplicativos. Tente atualizar a lista.
        </p>
      ) : !data ? (
        <p role="status" className="status-line">
          <AsciiSpinner /> Consultando aplicativos instalados…
        </p>
      ) : (
        <>
          <div className="app-filters">
            <label className="filter app-search">
              <Search size={17} />
              <input
                type="search"
                value={query}
                aria-label="Buscar por nome"
                placeholder="Buscar por nome"
                onChange={(e) => {
                  setQuery(e.target.value)
                  setPage(0)
                }}
              />
            </label>
            <div className="filter">
              <select
                aria-label="Volume"
                value={volume}
                onChange={(e) => {
                  const value = e.target.value
                  setPage(0)
                  setUnknown(value === 'unknown')
                  if (value !== 'unknown') onSelect(value)
                }}
              >
                <option value="">Todos os volumes</option>
                {selected && !data.volumes.some((v) => v.id === selected) && (
                  <option value={selected}>Volume indisponível</option>
                )}
                {data.volumes.map((v) => (
                  <option key={v.id} value={v.id}>
                    {v.mount}
                  </option>
                ))}
                <option value="unknown">Volume desconhecido</option>
              </select>
              <ChevronDown size={16} />
            </div>
            <div className="filter">
              <select
                aria-label="Tipo"
                value={type}
                onChange={(e) => {
                  setType(e.target.value)
                  setPage(0)
                }}
              >
                <option value="">Todos os tipos</option>
                <option value="apps">Aplicativos</option>
                <option value="games">Jogos</option>
              </select>
              <ChevronDown size={16} />
            </div>
          </div>
          {measuring && (
            <div className="app-measuring">
              <span role="status" className="app-measuring-label">
                <AsciiSpinner /> Medindo a pasta de {measuring.name}…
              </span>
              <button
                className="refresh"
                disabled={cancelling}
                onClick={cancel}
              >
                Cancelar
              </button>
            </div>
          )}
          {measureError && (
            <p role="alert" className="app-warning">
              {measureError}
            </p>
          )}
          {uninstallError && (
            <p role="alert" className="app-warning">
              {uninstallError}
            </p>
          )}
          {uninstallStatus && (
            <div className="app-uninstall-status" role="status">
              {uninstallStatus.message}
            </div>
          )}
          {confirmUninstall && (
            <div
              className="app-uninstall-confirm"
              role="region"
              aria-label="Confirmar desinstalação"
            >
              <p>
                Iniciar fluxo oficial de desinstalação para{' '}
                <strong>{confirmUninstall.name}</strong> (origem:{' '}
                <strong>{confirmUninstall.source}</strong>)?
              </p>
              <div className="app-uninstall-actions">
                <button
                  className="refresh"
                  disabled={uninstalling}
                  onClick={() => setConfirmUninstall(undefined)}
                >
                  Cancelar
                </button>
                <button
                  className="app-uninstall-btn"
                  disabled={uninstalling}
                  onClick={() => runUninstall(confirmUninstall)}
                >
                  {uninstalling ? 'Abrindo…' : 'Confirmar desinstalação'}
                </button>
              </div>
            </div>
          )}
          {data.warnings.length > 0 && (
            <div className="app-warning" role="status">
              <strong>Inventário parcial</strong>
              {data.warnings.map((message, i) => (
                <div key={i}>{message}</div>
              ))}
            </div>
          )}
          {!data.entries.length ? (
            <p role="status">Nenhum aplicativo encontrado.</p>
          ) : !results.length ? (
            <p role="status">Nenhum resultado para os filtros selecionados.</p>
          ) : (
            <>
              <div className="list-heading">
                <h2>
                  Instalações <span aria-live="polite">{results.length}</span>
                </h2>
                {pages > 1 && (
                  <nav
                    className="app-pages"
                    aria-label="Páginas de aplicativos"
                  >
                    <button
                      className="refresh"
                      aria-label="Página anterior"
                      disabled={!page}
                      onClick={() => setPage(page - 1)}
                    >
                      <ChevronLeft size={16} />
                    </button>
                    <small aria-live="polite">
                      {page + 1} de {pages}
                    </small>
                    <button
                      className="refresh"
                      aria-label="Próxima página"
                      disabled={page + 1 >= pages}
                      onClick={() => setPage(page + 1)}
                    >
                      <ChevronRight size={16} />
                    </button>
                  </nav>
                )}
              </div>
              <ul className="app-list">
                {results.slice(start, start + pageSize).map((entry) => (
                  <li key={entry.id}>
                    <AppIcon entry={entry} />
                    <div>
                      <h3>{entry.name}</h3>
                      <small>
                        {entry.source}
                        {entry.game && ' · Jogo'}
                        {entry.version && ' · Versão ' + entry.version}
                      </small>
                    </div>
                    <div className="app-paths">
                      {entry.paths.length
                        ? entry.paths.map((path) => (
                            <div key={path}>{path}</div>
                          ))
                        : 'Localização desconhecida'}
                    </div>
                    <div className="app-size">
                      {measurements.has(entry.id) ? (
                        <FolderSize result={measurements.get(entry.id)!} />
                      ) : entry.bytes === null ? (
                        entry.paths.length === 1 &&
                        entry.volumeIds.length === 1 ? (
                          <button
                            className="refresh"
                            disabled={!!measuring || cancelling}
                            onClick={() => measure(entry)}
                          >
                            Medir pasta
                          </button>
                        ) : (
                          <small>Tamanho desconhecido</small>
                        )
                      ) : (
                        <>
                          <strong>{size(entry.bytes)}</strong>
                          <small>
                            {entry.sizeSource || 'Origem não informada'}
                          </small>
                        </>
                      )}
                      <button
                        className="app-uninstall-link"
                        disabled={uninstalling}
                        aria-label={`Desinstalar ${entry.name}`}
                        onClick={() => {
                          setUninstallError('')
                          setUninstallStatus(undefined)
                          setConfirmUninstall(entry)
                        }}
                      >
                        Desinstalar
                      </button>
                    </div>
                  </li>
                ))}
              </ul>
            </>
          )}
        </>
      )}
    </>
  )
}
