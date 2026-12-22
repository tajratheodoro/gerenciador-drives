import { fireEvent, render, screen } from '@testing-library/react'
import { invoke } from '@tauri-apps/api/core'
import Cleanup, { type CleanupCandidate } from './Cleanup'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

const sample: CleanupCandidate[] = [
  {
    id: 'cln-1',
    path: 'C:\\Temp\\velho.tmp',
    reason: 'Arquivo temporário do usuário com mais de sete dias.',
    category: 'Temporários',
    ageSeconds: 8 * 86400,
    bytes: 2500,
    eligible: true,
    uncertain: false,
  },
  {
    id: 'cln-2',
    path: 'C:\\Local\\AppAntigo',
    reason: 'Possível resíduo de aplicativo removido. Ausência de registro exige inspeção manual.',
    category: 'Resíduos incertos',
    ageSeconds: 30 * 86400,
    bytes: 9000,
    eligible: false,
    uncertain: true,
  },
]

beforeEach(() => vi.mocked(invoke).mockReset())

it('inicia sem seleção e separa resíduos incertos dos itens elegíveis', async () => {
  vi.mocked(invoke).mockResolvedValueOnce(sample)
  render(<Cleanup />)
  fireEvent.click(screen.getByRole('button', { name: 'Verificação rápida' }))
  expect(invoke).toHaveBeenCalledWith('preview_cleanup')
  const checkbox = await screen.findByRole('checkbox', {
    name: /velho\.tmp/,
  })
  expect(checkbox).not.toBeChecked()
  expect(screen.getAllByRole('checkbox')).toHaveLength(1)
  expect(screen.getByText('0 selecionados')).toBeVisible()
  expect(
    screen.getByRole('heading', { name: /Resíduos incertos/ }),
  ).toBeVisible()
  expect(screen.getByText('C:\\Local\\AppAntigo')).toBeVisible()

  fireEvent.click(checkbox)
  expect(checkbox).toBeChecked()
  expect(screen.getByText('1 selecionado')).toBeVisible()
  expect(screen.getAllByText('2,5 KB')).toHaveLength(2)
})

it('exige confirmação antes de enviar seleção à Lixeira e exibe relatório', async () => {
  vi.mocked(invoke)
    .mockResolvedValueOnce(sample)
    .mockResolvedValueOnce({
      sent: 1,
      skipped: 0,
      sentBytes: 2500,
      freeDelta: 4096,
      errors: [],
    })
  render(<Cleanup />)
  fireEvent.click(screen.getByRole('button', { name: 'Verificação rápida' }))
  const checkbox = await screen.findByRole('checkbox', { name: /velho\.tmp/ })
  const sendBtn = screen.getByRole('button', { name: 'Enviar à Lixeira' })
  expect(sendBtn).toBeDisabled()
  fireEvent.click(checkbox)
  expect(sendBtn).toBeEnabled()
  fireEvent.click(sendBtn)
  expect(
    screen.getByRole('region', { name: 'Confirmar limpeza' }),
  ).toBeVisible()
  fireEvent.click(
    screen.getByRole('button', { name: 'Confirmar envio à Lixeira' }),
  )
  expect(invoke).toHaveBeenLastCalledWith('recycle_selected', {
    ids: ['cln-1'],
  })
  expect(
    await screen.findByText(/1 item enviado à Lixeira/),
  ).toBeVisible()
  expect(screen.getByText(/Ignorados: 0/)).toBeVisible()
})

it('mostra estado vazio e trata falha de leitura', async () => {
  vi.mocked(invoke)
    .mockRejectedValueOnce('Falha simulada')
    .mockResolvedValueOnce([])
  render(<Cleanup />)
  fireEvent.click(screen.getByRole('button', { name: 'Verificação rápida' }))
  expect(await screen.findByRole('alert')).toHaveTextContent('Falha simulada')
  fireEvent.click(screen.getByRole('button', { name: 'Verificação rápida' }))
  expect(
    await screen.findByText(/Nenhum item elegível ou resíduo encontrado/),
  ).toBeVisible()
})
