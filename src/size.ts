export function size(bytes: number) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB', 'PB']
  const index = Math.min(5, Math.floor(Math.log10(Math.max(1, bytes)) / 3))
  return (
    (bytes / 1000 ** index).toLocaleString('pt-BR', {
      maximumFractionDigits: 2,
    }) +
    ' ' +
    units[index]
  )
}
