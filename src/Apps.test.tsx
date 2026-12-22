import { fireEvent, render, screen } from '@testing-library/react'
import { invoke } from '@tauri-apps/api/core'
import Apps from './Apps'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

const app = {
  id: 'editor',
  name: 'Edição',
  source: 'Registro',
  game: false,
  version: '1.2',
  paths: ['C:\\Editor', 'D:\\Editor'],
  volumeIds: ['a', 'b'],
  bytes: 1200000,
  sizeSource: 'Estimativa',
  icon: null,
}
const inventory = {
  entries: [
    app,
    {
      ...app,
      id: 'j',
      game: true,
      name: 'Corrida',
      source: 'Steam',
      volumeIds: ['a'],
      paths: ['C:\\Steam'],
    },
    {
      ...app,
      id: 'u',
      name: 'Notas',
      source: 'AppX',
      volumeIds: [],
      paths: [],
      bytes: null,
      sizeSource: null,
      icon: 'https://example.invalid/icon.png',
    },
  ],
  warnings: ['Leitura incompleta'],
  volumes: [
    { id: 'a', mount: 'C:' },
    { id: 'b', mount: 'D:' },
  ],
}

beforeEach(() => vi.mocked(invoke).mockReset().mockResolvedValue(inventory))

it('consulta ao abrir e respeita o volume compartilhado sem perder outros caminhos', async () => {
  const onSelect = vi.fn()
  const { rerender } = render(
    <Apps active={false} selected="b" onSelect={onSelect} />,
  )
  expect(invoke).not.toHaveBeenCalled()
  rerender(<Apps active selected="b" onSelect={onSelect} />)
  expect(await screen.findByText('Edição')).toBeVisible()
  expect(invoke).toHaveBeenCalledWith('list_apps')
  for (const text of [
    'C:\\Editor',
    'D:\\Editor',
    '1,2 MB',
    'Estimativa',
    'Leitura incompleta',
  ])
    expect(screen.getByText(text)).toBeVisible()
  expect(screen.queryByText('Corrida')).toBeNull()
  fireEvent.change(screen.getByLabelText('Volume'), { target: { value: 'a' } })
  expect(onSelect).toHaveBeenCalledWith('a')
})

it('combina busca e tipo e separa instalações sem volume identificado', async () => {
  render(<Apps active selected="" onSelect={vi.fn()} />)
  await screen.findByText('Notas')
  expect(document.querySelector('img')).toBeNull()
  const search = screen.getByRole('searchbox')
  fireEvent.change(search, { target: { value: 'EDICAO' } })
  expect(screen.getByText('Edição')).toBeVisible()
  expect(screen.queryByText('Notas')).toBeNull()
  fireEvent.change(screen.getByLabelText('Tipo'), {
    target: { value: 'games' },
  })
  expect(screen.getByText(/Nenhum resultado/)).toBeVisible()
  fireEvent.change(search, { target: { value: '' } })
  expect(screen.getByText('Corrida')).toBeVisible()
  fireEvent.change(screen.getByLabelText('Tipo'), { target: { value: '' } })
  fireEvent.change(screen.getByLabelText('Volume'), {
    target: { value: 'unknown' },
  })
  expect(screen.getByText('Notas')).toBeVisible()
  expect(screen.queryByText('Edição')).toBeNull()
  expect(screen.getByText('Tamanho desconhecido')).toBeVisible()
})

it('permite repetir a leitura e distingue inventário vazio', async () => {
  vi.mocked(invoke)
    .mockRejectedValueOnce('Falha')
    .mockResolvedValueOnce({ ...inventory, entries: [], warnings: [] })
  render(<Apps active selected="" onSelect={vi.fn()} />)
  expect(await screen.findByRole('alert')).toBeVisible()
  fireEvent.click(screen.getByRole('button', { name: /Atualizar/ }))
  expect(await screen.findByText(/Nenhum aplicativo/)).toBeVisible()
})

it('mantém a mesma consulta ao sair e voltar durante a leitura', async () => {
  let resolve!: (result: typeof inventory) => void
  const promise = new Promise<typeof inventory>((done) => {
    resolve = done
  })
  vi.mocked(invoke).mockReturnValueOnce(promise)
  const props = { selected: '', onSelect: vi.fn() }
  const { rerender } = render(<Apps active {...props} />)
  rerender(<Apps active={false} {...props} />)
  rerender(<Apps active {...props} />)
  expect(invoke).toHaveBeenCalledTimes(1)
  resolve(inventory)
  expect(await screen.findByText('Edição')).toBeVisible()
})

it('pagina e volta ao início ao pesquisar', async () => {
  const entries = Array.from({ length: 26 }, (_, i) => ({
    ...app,
    id: String(i),
    name: 'App ' + i,
  }))
  vi.mocked(invoke).mockResolvedValueOnce({ ...inventory, entries })
  render(<Apps active selected="" onSelect={vi.fn()} />)
  fireEvent.click(await screen.findByRole('button', { name: 'Próxima página' }))
  expect(screen.getByText('App 25')).toBeVisible()
  fireEvent.change(screen.getByRole('searchbox'), {
    target: { value: 'App 0' },
  })
  expect(screen.getByText('App 0')).toBeVisible()
})

const folder = { ...app, bytes: null, paths: ['C:\\Editor'], volumeIds: ['a'] }
it.each([
  [0, 'Pasta medida'],
  [2, 'Pasta parcial · 2 itens ignorados'],
])(
  'mede somente pasta única de tamanho desconhecido, com %i omissões',
  async (skipped, label) => {
    vi.mocked(invoke)
      .mockResolvedValueOnce({
        ...inventory,
        entries: [
          folder,
          { ...folder, id: 'multi', paths: app.paths },
          { ...folder, id: 'none', volumeIds: [] },
          inventory.entries[1],
        ],
      })
      .mockResolvedValueOnce({ bytes: 3000, skipped })
    render(<Apps active selected="" onSelect={vi.fn()} />)
    fireEvent.click(await screen.findByRole('button', { name: /Medir pasta/ }))
    expect(invoke).toHaveBeenLastCalledWith('measure_app', { id: 'editor' })
    expect(await screen.findByText(label)).toBeVisible()
    expect(screen.getByText('3 KB')).toBeVisible()
  },
)

it('bloqueia medições paralelas e permite cancelar mesmo depois de filtrar', async () => {
  let reject!: (reason: string) => void
  vi.mocked(invoke)
    .mockResolvedValueOnce({
      ...inventory,
      entries: [folder, { ...folder, id: 'other', name: 'Outro' }],
    })
    .mockReturnValueOnce(
      new Promise((_, fail) => {
        reject = fail
      }),
    )
    .mockResolvedValueOnce(undefined)
  render(<Apps active selected="" onSelect={vi.fn()} />)
  const buttons = await screen.findAllByRole('button', { name: /Medir pasta/ })
  fireEvent.click(buttons[0])
  expect(buttons[1]).toBeDisabled()
  const refresh = screen.getByRole('button', { name: 'Atualizar' })
  expect(refresh).toBeDisabled()
  fireEvent.change(screen.getByRole('searchbox'), {
    target: { value: 'Outro' },
  })
  fireEvent.click(screen.getByRole('button', { name: /Cancelar/ }))
  expect(invoke).toHaveBeenLastCalledWith('cancel_measure', { id: 'editor' })
  reject('Medição cancelada')
  expect(await screen.findByText(/Medição cancelada/)).toBeVisible()
  expect(refresh).toBeEnabled()
})

it('informa falha de medição e permite tentar novamente', async () => {
  vi.mocked(invoke)
    .mockResolvedValueOnce({ ...inventory, entries: [folder] })
    .mockRejectedValueOnce('Acesso negado')
  render(<Apps active selected="" onSelect={vi.fn()} />)
  fireEvent.click(await screen.findByRole('button', { name: /Medir pasta/ }))
  expect(await screen.findByRole('alert')).toHaveTextContent(/Acesso negado/)
  expect(screen.getByRole('button', { name: /Medir pasta/ })).toBeEnabled()
})

it('confirma nome e origem antes de iniciar desinstalação oficial', async () => {
  vi.mocked(invoke)
    .mockResolvedValueOnce({ ...inventory, entries: [inventory.entries[1]] })
    .mockResolvedValueOnce({
      launched: true,
      mode: 'steam',
      message: 'Solicitação iniciada no Steam para Corrida.',
    })
  render(<Apps active selected="" onSelect={vi.fn()} />)
  fireEvent.click(
    await screen.findByRole('button', { name: 'Desinstalar Corrida' }),
  )
  const region = screen.getByRole('region', { name: 'Confirmar desinstalação' })
  expect(region).toHaveTextContent('Corrida')
  expect(region).toHaveTextContent('Steam')
  fireEvent.click(
    screen.getByRole('button', { name: 'Confirmar desinstalação' }),
  )
  expect(invoke).toHaveBeenLastCalledWith('uninstall', { appId: 'j' })
  expect(
    await screen.findByText(/Solicitação iniciada no Steam para Corrida/),
  ).toBeVisible()
})

it('mostra erro ao tentar desinstalar pacote protegido', async () => {
  vi.mocked(invoke)
    .mockResolvedValueOnce({ ...inventory, entries: [inventory.entries[2]] })
    .mockRejectedValueOnce('Este pacote é um componente protegido do Windows.')
  render(<Apps active selected="" onSelect={vi.fn()} />)
  fireEvent.click(
    await screen.findByRole('button', { name: 'Desinstalar Notas' }),
  )
  fireEvent.click(
    screen.getByRole('button', { name: 'Confirmar desinstalação' }),
  )
  expect(await screen.findByRole('alert')).toHaveTextContent(/protegido/)
})
