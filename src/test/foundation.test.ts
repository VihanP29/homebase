import { describe, expect, it } from 'vitest'
import fixtures from '../../contracts/fixtures/settings.json'
import { commandError, isSettings, isSettingsUpdate } from '../lib/contracts'
import { groupPlacements, movePlacement, seedBoard, seedGrid, validGrid, zoomAt } from '../dev/geometry'
import { decodeSettingWidget } from '../widgets/registry'

describe('settings wire contract', () => {
  it('accepts the shared native fixtures', () => {
    expect(isSettings(fixtures.default)).toBe(true)
    expect(isSettings(fixtures.updated)).toBe(true)
    expect(isSettingsUpdate(fixtures.update)).toBe(true)
    expect(commandError(fixtures.conflict)).toEqual(fixtures.conflict)
  })

  it('rejects malformed update data and redacts unknown errors', () => {
    for (const invalid of fixtures.invalidUpdates) expect(isSettingsUpdate(invalid)).toBe(false)
    expect(commandError('private error details')).toEqual({ code: 'unexpected', retryable: false })
    expect(commandError({ code: 'permission', retryable: false, message: 'secret' }))
      .toEqual({ code: 'permission', retryable: false })
    // The refused field survives, so views can name the problem; anything odd is dropped.
    expect(commandError({ code: 'validation', field: 'otherId', retryable: false }))
      .toEqual({ code: 'validation', field: 'otherId', retryable: false })
    expect(commandError({ code: 'validation', field: 42, retryable: false })).toEqual({ code: 'validation', retryable: false })
    expect(commandError({ code: 'validation', field: 'x'.repeat(65), retryable: false }))
      .toEqual({ code: 'validation', retryable: false })
  })
})

describe('development widget and layout contracts', () => {
  it('migrates only a known old config and keeps future versions unavailable', () => {
    const old = { name: 'Quick theme' }
    expect(decodeSettingWidget(0, old)).toEqual({ title: 'Quick theme', field: 'theme' })
    expect(old).toEqual({ name: 'Quick theme' })
    expect(decodeSettingWidget(99, old)).toBeUndefined()
    expect(decodeSettingWidget(1, { title: '', field: 'theme' })).toBeUndefined()
  })

  it('rejects overlapping, missing and out-of-bounds placements', () => {
    const grid = seedGrid()
    expect(validGrid(grid)).toBe(true)
    expect(validGrid(grid.slice(1))).toBe(false)
    expect(validGrid(grid.map(item => item.i === '1' ? { ...item, w: 6 } : item))).toBe(false)
    expect(validGrid(grid.map(item => item.i === '1' ? { ...item, x: -1 } : item))).toBe(false)
  })

  it('keeps the world point beneath the cursor fixed during zoom', () => {
    expect(zoomAt({ x: 10, y: 20, zoom: .5 }, 100, 100, 2)).toEqual({ x: -80, y: -60, zoom: 1 })
  })

  it('moves grouped placements without moving another reference to the same resource', () => {
    const seed = seedBoard(50)
    const grouped = groupPlacements(seed, '1', '2')
    const moved = movePlacement(grouped, '1', 16, 32)
    expect(moved[0]).toMatchObject({ x: 16, y: 32, target: 1 })
    expect(moved[1]).toMatchObject({ x: 236, y: 32, target: 2 })
    expect(moved[15]).toBe(seed[15])
    expect(moved[15].target).toBe(1)
  })
})
