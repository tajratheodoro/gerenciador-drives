import { act, render, screen, fireEvent } from '@testing-library/react'
import { invoke } from '@tauri-apps/api/core'
import Explorer from './Explorer'
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
const job = { id: 'a', mount: 'T:' }
const done = {
  elapsedSeconds: 3661,
  remainingSeconds: null,
  state: 'done',
  processed: 56,
  allocated: 12000,
  logical: 9000,
  skipped: 2,
  duplicates: 1,
  error: null,
}
const call = vi.mocked(invoke)
afterEach(() => {
  vi.useRealTimers()
  call.mockReset()
})

it('aguarda confirmação do cancelamento e interrompe as consultas', async () => {
  vi.useFakeTimers()
  const close = vi.fn()
  const progress = vi.fn()
  call
    .mockResolvedValueOnce({ ...done, state: 'running', remainingSeconds: 75 })
    .mockResolvedValueOnce(undefined)
    .mockResolvedValueOnce({ ...done, state: 'cancelled' })
  await act(async () => {
    render(<Explorer job={job} onClose={close} onProgress={progress} />)
  })
  expect(progress).toHaveBeenLastCalledWith(expect.stringContaining('01:01:01'))
  expect(screen.getByText('01:01:01')).toBeVisible()
  expect(screen.getByText('≈ 00:01:15')).toBeVisible()
  expect(screen.queryByText('12 KB')).toBeNull()
  fireEvent.click(screen.getByRole('button', { name: /Cancelar/ }))
  expect(call).toHaveBeenCalledWith('cancel_scan', { id: 'a' })
  expect(screen.queryByText('Fechar')).toBeNull()
  await act(() => vi.advanceTimersByTimeAsync(1500))
  expect(call).toHaveBeenCalledTimes(3)
  expect(screen.getByText(/Análise cancelada/)).toBeVisible()
  expect(screen.queryByText(/Tempo restante/)).toBeNull()
  fireEvent.click(screen.getByText('Fechar'))
  expect(close).toHaveBeenCalledOnce()
})

it('mostra acesso parcial, explora pastas, pagina e revela por índice', async () => {
  const folder = {
    index: 4,
    name: 'Fotos',
    folder: true,
    path: 'T:\\Fotos',
    allocated: 5000,
    logical: 4000,
  }
  const file = {
    ...folder,
    index: 9,
    name: 'a.png',
    folder: false,
    path: 'T:\\Fotos\\a.png',
  }
  const trail = [{ index: 0, name: 'T:' }]
  call
    .mockResolvedValueOnce(done)
    .mockResolvedValueOnce({ trail, items: [folder], total: 1 })
    .mockResolvedValueOnce({
      trail: [...trail, folder],
      items: [file],
      total: 51,
    })

    .mockResolvedValueOnce({
      trail,
      items: [{ ...file, name: 'b.png' }],
      total: 51,
    })
    .mockResolvedValueOnce({ trail, items: [file], total: 1 })
    .mockRejectedValueOnce('Arquivo alterado')
  render(<Explorer job={job} onClose={vi.fn()} />)
  fireEvent.click(await screen.findByText('Fotos'))
  expect(screen.getByText(/Acesso parcial/)).toBeVisible()
  expect(screen.getByText('12 KB')).toBeVisible()
  expect(screen.getByText('9 KB')).toBeVisible()
  expect(await screen.findByText('a.png')).toBeVisible()
  expect(call).toHaveBeenCalledWith('scan_page', {
    id: 'a',
    folder: 4,
    largest: false,
    offset: 0,
  })

  fireEvent.click(await screen.findByText('Próxima'))
  expect(await screen.findByText('b.png')).toBeVisible()
  expect(call).toHaveBeenCalledWith('scan_page', {
    id: 'a',
    folder: 4,
    largest: false,
    offset: 50,
  })
  fireEvent.click(screen.getByText('Maiores arquivos'))
  expect(await screen.findByText(file.path)).toBeVisible()
  expect(call).toHaveBeenCalledWith('scan_page', {
    id: 'a',
    folder: 0,
    largest: true,
    offset: 0,
  })
  fireEvent.click(screen.getByRole('button', { name: /Explorador.*a.png/ }))
  expect(call).toHaveBeenCalledWith('reveal_item', { id: 'a', index: 9 })
  expect(await screen.findByRole('alert')).toHaveTextContent('Arquivo alterado')
})
