import { fireEvent, render, screen } from '@testing-library/react'
import { invoke } from '@tauri-apps/api/core'
import Transfers from './Transfers'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

beforeEach(() => vi.mocked(invoke).mockReset())

it('prepara backup verificado e lista diário com avisos', async () => {
  vi.mocked(invoke)
    .mockResolvedValueOnce([]) // list_transfers inicial
    .mockResolvedValueOnce('sel-1')
    .mockResolvedValueOnce('sel-2')
    .mockResolvedValueOnce('sel-3')
    .mockResolvedValueOnce('tr-123')
    .mockResolvedValueOnce([
      {
        id: 'tr-123',
        source: 'C:\\Fotos',
        target: 'D:\\Fotos',
        backup: 'E:\\Backup\\tr-123',
        stage: 'backup_verified',
        totalBytes: 4096,
        fileCount: 2,
        createdSecs: 100,
        warnings: ['Origem e backup estão na mesma unidade física/letra.'],
      },
    ])

  render(<Transfers />)
  fireEvent.change(screen.getByLabelText('Pasta de origem'), {
    target: { value: 'C:\\Fotos' },
  })
  fireEvent.change(screen.getByLabelText('Pasta de destino'), {
    target: { value: 'D:\\Fotos' },
  })
  fireEvent.change(
    screen.getByLabelText('Pasta de backup (fora da origem e do destino)'),
    { target: { value: 'E:\\Backup' } },
  )
  fireEvent.click(
    screen.getByRole('button', { name: 'Preparar backup verificado' }),
  )

  expect(await screen.findByText(/diário tr-123/)).toBeVisible()
  expect(invoke).toHaveBeenCalledWith('prepare_transfer', {
    selectionId: 'sel-1',
    targetId: 'sel-2',
    backupId: 'sel-3',
  })
  expect(screen.getByText('Backup verificado')).toBeVisible()
  expect(screen.getByText(/mesma unidade/)).toBeVisible()
})

it('mostra erro quando validação do backup é recusada', async () => {
  vi.mocked(invoke)
    .mockResolvedValueOnce([])
    .mockRejectedValueOnce('Origem e destino não podem se sobrepor.')

  render(<Transfers />)
  fireEvent.change(screen.getByLabelText('Pasta de origem'), {
    target: { value: 'C:\\Fotos' },
  })
  fireEvent.change(screen.getByLabelText('Pasta de destino'), {
    target: { value: 'C:\\Fotos\\Sub' },
  })
  fireEvent.change(
    screen.getByLabelText('Pasta de backup (fora da origem e do destino)'),
    { target: { value: 'D:\\Backup' } },
  )
  fireEvent.click(
    screen.getByRole('button', { name: 'Preparar backup verificado' }),
  )
  expect(await screen.findByRole('alert')).toHaveTextContent(/sobrepor/)
})

it('executa cópia verificada, confirma retirada dos originais e restaura backup', async () => {
  const verified = {
    id: 'tr-99',
    source: 'C:\\Fotos',
    target: 'D:\\Fotos',
    backup: 'E:\\Backup\\tr-99',
    stage: 'backup_verified',
    totalBytes: 2048,
    fileCount: 1,
    createdSecs: 200,
    warnings: [],
  }
  const copied = { ...verified, stage: 'copied_verified' }
  const recycled = { ...verified, stage: 'originals_recycled' }

  vi.mocked(invoke)
    .mockResolvedValueOnce([verified]) // list_transfers inicial
    .mockResolvedValueOnce({
      processed: 1,
      skipped: 0,
      bytes: 2048,
      stage: 'copied_verified',
      errors: [],
    })
    .mockResolvedValueOnce([copied]) // refresh após cópia
    .mockResolvedValueOnce({
      processed: 1,
      skipped: 0,
      bytes: 2048,
      stage: 'originals_recycled',
      errors: [],
    })
    .mockResolvedValueOnce([recycled]) // refresh após retirada
    .mockResolvedValueOnce('sel-restore')
    .mockResolvedValueOnce({
      processed: 1,
      skipped: 0,
      bytes: 2048,
      stage: 'restored',
      errors: [],
    })

  render(<Transfers />)
  fireEvent.click(
    await screen.findByRole('button', { name: 'Copiar e verificar destino' }),
  )
  expect(await screen.findByText(/Cópia verificada concluída/)).toBeVisible()

  fireEvent.click(
    screen.getByRole('button', { name: 'Enviar originais à Lixeira' }),
  )
  expect(
    screen.getByRole('region', { name: 'Confirmar retirada dos originais' }),
  ).toBeVisible()
  fireEvent.click(screen.getByRole('button', { name: 'Confirmar retirada' }))
  expect(await screen.findByText(/1 original enviado à Lixeira/)).toBeVisible()

  fireEvent.change(
    screen.getByLabelText('Pasta vazia para restaurar tr-99'),
    { target: { value: 'F:\\Restaurado' } },
  )
  fireEvent.click(screen.getByRole('button', { name: 'Restaurar' }))
  expect(await screen.findByText(/Backup restaurado/)).toBeVisible()
  expect(invoke).toHaveBeenLastCalledWith('restore', {
    id: 'tr-99',
    folderId: 'sel-restore',
  })
})
