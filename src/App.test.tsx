import { fireEvent, render, screen, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, expect, it, vi } from 'vitest'
import App from './App'

vi.mock('./Disks', () => ({ default: () => <h1>Discos</h1> }))

afterEach(() => {
  localStorage.clear()
  delete document.documentElement.dataset.theme
})

it('abre em Discos e permite selecionar outra aba pelo nome', () => {
  render(<App />)
  expect(screen.getByRole('heading', { name: 'Discos' })).toBeVisible()
  expect(screen.getAllByRole('tab')).toHaveLength(5)
  fireEvent.click(screen.getByRole('tab', { name: 'Limpeza' }))
  expect(screen.getByRole('heading', { name: 'Limpeza' })).toBeVisible()
  const panel = screen.getByRole('tabpanel', { name: 'Limpeza' })
  expect(
    within(panel).getByRole('button', { name: 'Verificação rápida' }),
  ).toBeVisible()
  expect(screen.queryByRole('heading', { name: 'Discos' })).toBeNull()
})

it('move o foco e seleciona as cinco abas com setas, Home e End', async () => {
  const user = userEvent.setup()
  render(<App />)
  await user.tab()
  expect(screen.getByRole('tab', { name: 'Discos' })).toHaveFocus()
  for (const [key, name] of [
    ['ArrowRight', 'Aplicativos'],
    ['ArrowRight', 'Limpeza'],
    ['ArrowRight', 'Transferências'],
    ['ArrowRight', 'Monitor'],
    ['ArrowRight', 'Discos'],
    ['ArrowLeft', 'Monitor'],
    ['Home', 'Discos'],
    ['End', 'Monitor'],
  ]) {
    await user.keyboard(`{${key}}`)
    const tab = screen.getByRole('tab', { name, selected: true })
    expect(tab).toHaveFocus()
    expect(tab).toHaveAttribute('tabindex', '0')
    expect(tab).toHaveAttribute('title', name)
    expect(screen.getByRole('tabpanel', { name })).toBeVisible()
  }
  await user.tab()
  expect(screen.getByRole('button', { name: /tema claro/i })).toHaveFocus()
})

it('inicia no escuro e recupera a preferência após reabrir', () => {
  const { unmount } = render(<App />)
  expect(document.documentElement.dataset.theme).toBe('dark')
  fireEvent.click(screen.getByRole('button', { name: /tema claro/i }))
  expect(document.documentElement.dataset.theme).toBe('light')
  unmount()
  delete document.documentElement.dataset.theme
  render(<App />)
  expect(document.documentElement.dataset.theme).toBe('light')
  fireEvent.click(screen.getByRole('button', { name: /tema escuro/i }))
  expect(document.documentElement.dataset.theme).toBe('dark')
})
