import { render, screen, fireEvent } from '@testing-library/react'
import { invoke } from '@tauri-apps/api/core'
import Disks from './Disks'
vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(),
  isTauri: () => true,
}))

it('distingue rótulos iguais e preserva a unidade indisponível', async () => {
  vi.mocked(invoke).mockResolvedValue([
    { id: 'first', label: 'Dados', mount: 'C:', total: 1000, free: 250 },
    { id: 'second', label: 'Dados', mount: 'D:', total: null, free: null },
    { id: 'third', label: 'Arquivo', mount: 'E:', total: 0, free: 0 },
  ])
  render(<Disks />)
  expect(await screen.findAllByText('Indisponível')).toHaveLength(2)
  expect(screen.getByText('75%')).toBeVisible()
  fireEvent.change(screen.getByRole('combobox'), {
    target: { value: 'second' },
  })
  expect(screen.queryByText('75%')).toBeNull()
  expect(document.body.textContent).not.toMatch(/NaN|Infinity/)
})

it('permite repetir a leitura após falha', async () => {
  vi.mocked(invoke).mockRejectedValueOnce(Error()).mockResolvedValueOnce([])
  render(<Disks />)
  expect(await screen.findByRole('alert')).toBeVisible()
  fireEvent.click(screen.getByRole('button', { name: /Atualizar/ }))
  expect(await screen.findByText(/Nenhum volume/)).toBeVisible()
})
