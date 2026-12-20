import { useEffect, useState } from 'react'
import { invoke, isTauri } from '@tauri-apps/api/core'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { listenForChange } from '../../lib/native'
import { captureError, type CaptureError } from '../capture/client'
import { localReadOptions, localWriteOptions } from '../settings/query'
import type { CsvInput, ExportResult, FinanceAction, ImportCounts, Overview, Preview, Settings, Transaction } from './contracts'
import { todayLocal } from './format'

const financeKey = ['finance'] as const

async function call<T>(command: string, request?: object): Promise<T> {
  if (!isTauri()) throw captureError({ code: 'unavailable', retryable: false })
  try {
    return await invoke<T>(`finance_${command}`, request ? { request } : undefined)
  } catch (error) {
    throw captureError(error)
  }
}

export function useFinanceToday() {
  const [today, setToday] = useState(todayLocal)
  useEffect(() => {
    const update = () => setToday(todayLocal())
    const timer = window.setInterval(update, 60_000)
    window.addEventListener('focus', update)
    return () => { window.clearInterval(timer); window.removeEventListener('focus', update) }
  }, [])
  return today
}

export function useFinanceOverview(month: string, today: string) {
  return useQuery<Overview, CaptureError>({
    ...localReadOptions, queryKey: [...financeKey, 'overview', month, today],
    queryFn: () => call<Overview>('overview', { month, today }),
  })
}

export function useFinanceSettings() {
  return useQuery<Settings, CaptureError>({
    ...localReadOptions, queryKey: [...financeKey, 'settings'],
    queryFn: () => call<Settings>('settings'),
  })
}

export function useFinanceTransaction(id: string | null) {
  return useQuery<Transaction, CaptureError>({
    ...localReadOptions, enabled: !!id, queryKey: [...financeKey, 'transaction', id],
    queryFn: () => call<Transaction>('get_transaction', { id }),
  })
}

export function useFinanceAction() {
  const client = useQueryClient()
  return useMutation<unknown, CaptureError, { action: FinanceAction; request: object }>({
    ...localWriteOptions,
    mutationFn: ({ action, request }: { action: FinanceAction; request: object }) => call<unknown>(action, request),
    onSettled: () => client.invalidateQueries({ queryKey: financeKey }),
  })
}

export function useCsvActions() {
  const client = useQueryClient()
  const preview = useMutation<Preview, CaptureError, CsvInput>({
    ...localWriteOptions, mutationFn: (input: CsvInput) => call<Preview>('preview_import', input),
  })
  const importer = useMutation<ImportCounts, CaptureError, { id: string; fileName: string; input: CsvInput }>({
    ...localWriteOptions,
    mutationFn: (request: { id: string; fileName: string; input: CsvInput }) => call<ImportCounts>('import_csv', request),
    onSettled: () => client.invalidateQueries({ queryKey: financeKey }),
  })
  const exporter = useMutation<ExportResult, CaptureError, { from: string; to: string }>({
    ...localWriteOptions,
    mutationFn: (range: { from: string; to: string }) => call<ExportResult>('export_csv', range),
  })
  return { preview, importer, exporter }
}

export function useFinanceEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let disposed = false
    const refresh = () => { void client.invalidateQueries({ queryKey: financeKey }) }
    const subscriptions = (['finance', 'shopping'] as const).map(scope =>
      listenForChange(scope, refresh).then(remove => {
        if (disposed) remove()
        else return remove
      }).catch(() => undefined))
    window.addEventListener('focus', refresh)
    window.addEventListener('online', refresh)
    return () => {
      disposed = true
      for (const subscription of subscriptions) void subscription.then(remove => remove?.())
      window.removeEventListener('focus', refresh)
      window.removeEventListener('online', refresh)
    }
  }, [client])
}
