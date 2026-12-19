import { useEffect } from 'react'
import { mutationOptions, queryOptions, type QueryClient, useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import type { CommandError } from '../../lib/contracts'
import { listenForChange, type ChangeScope } from '../../lib/native'
import { localReadOptions, localWriteOptions } from '../settings/query'
import { learningClient } from './client'
import type { LearningOverview, TopicDetail, TopicRef } from './contracts'

/** Every learning query lives under this key. */
export const learningKey = ['learning'] as const
export const learningOverviewKey = [...learningKey, 'overview'] as const
export const topicKey = (id: string) => [...learningKey, 'topic', id] as const
export const projectTopicsKey = (projectId: string) => [...learningKey, 'project', projectId] as const

export function learningOptions() {
  return queryOptions<LearningOverview, CommandError>({
    ...localReadOptions, queryKey: learningOverviewKey, queryFn: learningClient.overview,
  })
}

export function topicOptions(id: string) {
  return queryOptions<TopicDetail, CommandError>({
    ...localReadOptions, queryKey: topicKey(id), queryFn: () => learningClient.detail(id),
  })
}

export const useLearning = () => useQuery(learningOptions())
export const useTopic = (id: string) => useQuery({ ...topicOptions(id), enabled: id !== '' })

/** Topics linked to a project (for the project page's topic picker). */
export const useProjectTopics = (projectId: string) => useQuery<TopicRef[], CommandError>({
  ...localReadOptions, queryKey: projectTopicsKey(projectId), queryFn: () => learningClient.projectTopics(projectId),
  enabled: projectId !== '',
})

/** The topic an Inbox capture was turned into (null when it was not). */
export const useInboxTopic = (itemId: string) => useQuery<string | null, CommandError>({
  ...localReadOptions, queryKey: [...learningKey, 'inbox', itemId], queryFn: () => learningClient.inboxTopic(itemId),
})

export const refreshLearning = (client: QueryClient) => client.invalidateQueries({ queryKey: learningKey })

/** Other workspaces a learning write can change. */
export type Touches = readonly ('resources' | 'projects' | 'boards' | 'capture')[]

/**
 * A learning write. Always reconciled by refetch (a failure can follow a
 * commit whose reply was lost). `touches` also refreshes other workspaces.
 */
export function learningWriteOptions<V, T>(client: QueryClient, mutationFn: (value: V) => Promise<T>, touches: Touches = []) {
  return mutationOptions<T, CommandError, V>({
    ...localWriteOptions,
    mutationFn,
    onSettled: async () => {
      for (const scope of touches) void client.invalidateQueries({ queryKey: [scope] })
      await refreshLearning(client)
    },
  })
}

export function useLearningWrite<V, T>(mutationFn: (value: V) => Promise<T>, touches: Touches = []) {
  return useMutation(learningWriteOptions(useQueryClient(), mutationFn, touches))
}

/** Scopes whose changes show up in learning views. */
export const learningScopes: readonly ChangeScope[] = ['learning', 'resources', 'projects', 'capture', 'boards', 'settings']

/** Refresh learning queries on learning, resource, project, note, board and settings changes. Mount once (App). */
export function useLearningEvents() {
  const client = useQueryClient()
  useEffect(() => {
    let active = true
    const stops: (() => void)[] = []
    const refresh = () => { void refreshLearning(client) }
    for (const scope of learningScopes) {
      void listenForChange(scope, refresh).then(unlisten => {
        if (active) stops.push(unlisten)
        else unlisten()
      }).catch(() => { /* Focus refresh and explicit retry still reconcile. */ })
    }
    return () => {
      active = false
      stops.forEach(stop => stop())
    }
  }, [client])
}
