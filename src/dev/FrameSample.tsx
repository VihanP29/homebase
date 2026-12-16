import { useEffect, useRef, useState } from 'react'
import { Button } from '../components/ui'

const sampleDuration = 10_000

export function p95FrameInterval(samples: readonly number[]): number | undefined {
  const ranked = [...samples].sort((left, right) => left - right)
  return ranked[Math.ceil(ranked.length * .95) - 1]
}

type FrameSampleProps = {
  requestedAt: number
  instruction: string
  ready?: boolean
}

/** Measure frame intervals while the tester moves/resizes a card or pans the board. */
export function FrameSample({ requestedAt, instruction, ready = true }: FrameSampleProps) {
  const request = useRef<number | undefined>(undefined)
  const [firstFrame, setFirstFrame] = useState<{ duration: number; width: number }>()
  const [viewportWidth, setViewportWidth] = useState(() => window.innerWidth)
  const [result, setResult] = useState('')
  const [running, setRunning] = useState(false)

  useEffect(() => {
    if (!ready) return
    // The second callback is the first observable frame after the committed
    // canvas had a paint opportunity. It includes scheduling overhead.
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(now => setFirstFrame({
        duration: Math.max(0, now - requestedAt),
        width: window.innerWidth,
      }))
    })
    return () => cancelAnimationFrame(frame)
  }, [ready, requestedAt])

  useEffect(() => {
    function stopSample(message?: string) {
      if (request.current === undefined) return
      cancelAnimationFrame(request.current)
      request.current = undefined
      if (message) {
        setRunning(false)
        setResult(message)
      }
    }
    function resize() {
      setViewportWidth(window.innerWidth)
      stopSample('Sample cancelled. Keep the window size fixed and try again.')
    }
    function visibilityChange() {
      if (document.hidden) stopSample('Sample cancelled. Keep the gallery visible and try again.')
    }
    window.addEventListener('resize', resize)
    document.addEventListener('visibilitychange', visibilityChange)
    return () => {
      stopSample()
      window.removeEventListener('resize', resize)
      document.removeEventListener('visibilitychange', visibilityChange)
    }
  }, [])

  function measure() {
    if (request.current !== undefined) return
    const samples: number[] = []
    let start: number | undefined
    let previous: number | undefined
    setResult(instruction)
    setRunning(true)
    function frame(now: number) {
      start ??= now
      if (previous !== undefined) samples.push(now - previous)
      previous = now
      if (now - start < sampleDuration) {
        request.current = requestAnimationFrame(frame)
        return
      }
      const p95 = p95FrameInterval(samples)
      setResult(p95 === undefined
        ? 'No frame intervals recorded.'
        : `p95 ${p95.toFixed(1)} ms across ${samples.length} intervals at ${viewportWidth} px`)
      setRunning(false)
      request.current = undefined
    }
    request.current = requestAnimationFrame(frame)
  }

  return <>
    <p className="muted trial-readback">
      Viewport {viewportWidth} px · {firstFrame === undefined
        ? 'Preparing canvas'
        : `First frame ${firstFrame.duration.toFixed(1)} ms at ${firstFrame.width} px`}
    </p>
    <div className="gallery-actions">
      <Button onClick={measure} disabled={running || !ready}>Sample frame intervals</Button>
    </div>
    <p role="status" className="muted trial-readback">{result}</p>
  </>
}
