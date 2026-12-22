import { act, render, screen } from '@testing-library/react'
import { invoke } from '@tauri-apps/api/core'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import Monitor, { appendSample, type Snapshot } from './Monitor'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

function makeSnapshot(timestampMs: number, overrides: Partial<Snapshot> = {}): Snapshot {
  return {
    timestampMs,
    cpuPercent: 25,
    cpuTempC: null,
    ramUsedBytes: 8_000_000_000,
    ramTotalBytes: 16_000_000_000,
    gpuPercent: null,
    gpuTempC: null,
    disks: [
      {
        name: 'Disco 0',
        activePercent: 12,
        readBytesPerSec: 1_500_000,
        writeBytesPerSec: 500_000,
        tempC: null,
      },
    ],
    ...overrides,
  }
}

beforeEach(() => {
  vi.useFakeTimers()
  vi.setSystemTime(new Date('2026-12-22T03:00:00Z'))
  vi.mocked(invoke).mockReset()
})

afterEach(() => {
  vi.useRealTimers()
})

it('mantém no máximo 5 minutos (150 amostras) ao avançar 302 segundos', () => {
  let history: Snapshot[] = []
  const start = Date.now()
  for (let elapsed = 0; elapsed <= 302; elapsed += 2) {
    history = appendSample(history, makeSnapshot(start + elapsed * 1000))
  }
  expect(history).toHaveLength(150)
  expect(history[0].timestampMs).toBe(start + 4 * 1000)
  expect(history[149].timestampMs).toBe(start + 302 * 1000)
})

it('consulta a cada 2s apenas com a aba aberta e não substitui ausência por zero', async () => {
  vi.mocked(invoke).mockImplementation(async () => makeSnapshot(Date.now()))
  const { rerender } = render(<Monitor active={false} />)
  await act(async () => {
    vi.advanceTimersByTime(6000)
  })
  expect(invoke).not.toHaveBeenCalled()

  rerender(<Monitor active />)
  await act(async () => {
    await Promise.resolve()
  })
  expect(invoke).toHaveBeenCalledWith('sample')
  expect(screen.getAllByText(/Indisponível/).length).toBeGreaterThanOrEqual(2)

  await act(async () => {
    vi.advanceTimersByTime(4000)
    await Promise.resolve()
  })
  const callsWhenActive = vi.mocked(invoke).mock.calls.length
  expect(callsWhenActive).toBeGreaterThanOrEqual(3)

  rerender(<Monitor active={false} />)
  await act(async () => {
    vi.advanceTimersByTime(6000)
  })
  expect(vi.mocked(invoke).mock.calls.length).toBe(callsWhenActive)
})

it('sinaliza leitura vencida sem exibi-la como zero', async () => {
  vi.mocked(invoke).mockResolvedValueOnce(
    makeSnapshot(Date.now() - 15_000, { cpuPercent: null }),
  )
  render(<Monitor active />)
  await act(async () => {
    await Promise.resolve()
  })
  expect(screen.getByRole('status')).toHaveTextContent(/desatualizada/i)
})
