import { useSyncExternalStore } from 'react'
import { createEditorStore } from './draft'

/** Customize draft for the active layout; lives outside Home so it survives navigation. */
export const editor = createEditorStore()
export const useEditor = () => useSyncExternalStore(editor.subscribe, editor.get)
