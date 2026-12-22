import { test, expect } from '@playwright/test'

test('painel em dois temas e larguras, com volumes sintéticos', async ({
  page,
}) => {
  await page.addInitScript(() => {
    const names = [
      'Sistema',
      'Arquivos',
      'Jogos',
      'Trabalho',
      'Fotos',
      'Backup',
    ]
    Object.assign(window, {
      isTauri: true,
      __TAURI_INTERNALS__: {
        invoke: async () =>
          names.map((label, i) => ({
            id: String(i),
            label,
            mount: String.fromCharCode(67 + i) + ':\\',
            total: 500e9,
            free: [112, 375, 78, 220, 326, 425][i] * 1e9,
          })),
      },
    })
  })
  await page.goto('/')
  await expect(page.getByRole('article')).toHaveCount(6)
  for (const [width, height] of [
    [1120, 760],
    [480, 640],
    [320, 540],
  ]) {
    await page.setViewportSize({ width, height })
    for (const theme of ['dark', 'light']) {
      await expect(page.locator('html')).toHaveAttribute('data-theme', theme)
      await page.evaluate(() => document.fonts.ready.then(() => true))
      expect(
        await page.evaluate(() => document.documentElement.scrollWidth),
      ).toBeLessThanOrEqual(width)
      await page.screenshot({
        path: 'test-results/' + theme + width + '.png',
        fullPage: true,
      })
      await page.getByRole('button', { name: /tema/i }).click()
    }
  }
})
