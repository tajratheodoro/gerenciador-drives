import { test, expect } from '@playwright/test'

test('mantém progresso entre abas, cancela e abre uma nova análise', async ({
  page,
}) => {
  await page.addInitScript(() => {
    let starts = 0,
      cancelled = false
    const mount = 'T:\\'
    const items = [
      'Projetos',
      'Biblioteca',
      'Fotos',
      'Downloads',
      'Documentos',
    ].map((name, i) => ({
      index: i + 1,
      name,
      folder: true,
      path: mount + name,
      allocated: [101, 65, 41, 8, 3][i] * 1e9,
      logical: [100, 64, 40, 7, 2][i] * 1e9,
    }))
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        invoke: async (
          command: string,
          args: { volumeId?: string; id?: string },
        ) => {
          if (command === 'list_volumes')
            return [
              {
                id: 'guid',
                mount,
                label: 'Arquivos',
                total: 500e9,
                free: 210e9,
              },
            ]
          if (command === 'start_scan' && args.volumeId === 'guid')
            return String(++starts)
          if (args.id !== String(starts)) throw Error('Tarefa incorreta')
          if (command === 'cancel_scan') {
            cancelled = true
            return
          }
          if (command === 'close_scan') return
          if (command === 'scan_status')
            return {
              state: starts > 1 ? 'done' : cancelled ? 'cancelled' : 'running',
              processed: 74312,
              elapsedSeconds: 65,
              remainingSeconds: 105,
              skipped: 0,
              duplicates: 0,
              allocated: 218e9,
              logical: 213e9,
              error: null,
            }
          if (command === 'scan_page')
            return {
              trail: [{ index: 0, name: mount }],
              items,
              total: items.length,
            }
          throw Error(command)
        },
      },
    })
  })
  await page.setViewportSize({ width: 1120, height: 760 })
  await page.goto('/')
  const analyze = page.getByRole('button', { name: /Analisar/ })
  await analyze.click()
  await page.getByRole('tab', { name: 'Monitor' }).click()
  await page.getByRole('button', { name: /74.312 itens.*Ver análise/ }).click()
  await page.getByRole('button', { name: 'Cancelar análise' }).click()
  await expect(page.getByText(/Análise cancelada/)).toBeVisible()
  await page.getByRole('button', { name: 'Fechar' }).click()
  await expect(analyze).toBeFocused()
  await analyze.click()
  await expect(page.getByText('Projetos', { exact: true })).toBeVisible()
  await page.screenshot({ path: 'test-results/scan.png', fullPage: true })
  await page.setViewportSize({ width: 320, height: 520 })
  expect(
    await page.evaluate(() => document.documentElement.scrollWidth),
  ).toBeLessThanOrEqual(320)
})
