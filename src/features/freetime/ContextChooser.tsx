// The Free-Time context chooser (owner: Agent M): available time, energy,
// activity, then optional setting, medium, budget and location.
import { useId, useState } from 'react'
import { Button } from '../../components/ui'
import { activities, budgets, energies, timeWindows, type Activity, type Budget, type Energy, type FreeTimeContext, type Medium, type Setting } from './contracts'
import { activeFilters, activityLabels, activityTone, budgetLabels, energyLabels, windowLabels } from './rules'

export function ContextChooser({ context, onChange }: { context: FreeTimeContext; onChange: (context: FreeTimeContext) => void }) {
  const [more, setMore] = useState(activeFilters(context) > 0)
  const ids = useId()
  const set = (patch: Partial<FreeTimeContext>) => onChange({ ...context, ...patch })
  const extra = activeFilters(context)
  return <section className="card ft-context" aria-label="Your free time">
    <div className="ft-row">
      <span className="ft-label" id={`${ids}-time`}>Available time</span>
      <div className="ft-segments" role="group" aria-labelledby={`${ids}-time`}>
        {timeWindows.map(window => <Button key={window} aria-pressed={context.window === window}
          className={context.window === window ? 'primary' : ''} onClick={() => set({ window })}>{windowLabels[window]}</Button>)}
      </div>
      <label className="ft-energy">
        <span className="small muted">Energy</span>
        <select value={context.energy ?? ''} onChange={event => set({ energy: (event.target.value || undefined) as Energy | undefined })}>
          <option value="">Any</option>
          {energies.map(energy => <option key={energy} value={energy}>{energyLabels[energy]}</option>)}
        </select>
      </label>
    </div>
    <div className="ft-row ft-divided">
      <span className="ft-label" id={`${ids}-activity`}>Activity</span>
      <div className="ft-chips" role="group" aria-labelledby={`${ids}-activity`}>
        <button type="button" className="ft-chip" data-tone="any" aria-pressed={!context.activity}
          onClick={() => set({ activity: undefined })}>Any</button>
        {activities.map(activity => <button type="button" key={activity} className="ft-chip" data-tone={activityTone[activity]}
          aria-pressed={context.activity === activity}
          onClick={() => set({ activity: context.activity === activity ? undefined : activity as Activity })}>{activityLabels[activity]}</button>)}
      </div>
      <Button aria-expanded={more} aria-controls={`${ids}-more`} onClick={() => setMore(open => !open)}>
        More filters{extra > 0 ? ` (${extra})` : ''} {more ? '▴' : '▾'}</Button>
    </div>
    {more && <div className="ft-more-filters" id={`${ids}-more`}>
      <Choice legend="Where" value={context.setting ?? 'either'} onChange={value => set({ setting: value as Setting })}
        options={[['either', 'Anywhere'], ['indoor', 'Indoors'], ['outdoor', 'Outdoors']]} />
      <Choice legend="How" value={context.medium ?? 'either'} onChange={value => set({ medium: value as Medium })}
        options={[['either', 'Either'], ['digital', 'On a screen'], ['physical', 'Away from screens']]} />
      <label className="ft-field">Budget
        <select value={context.budget ?? 'any'} onChange={event => set({ budget: event.target.value as Budget })}>
          {budgets.map(budget => <option key={budget} value={budget}>{budgetLabels[budget]}</option>)}
        </select>
      </label>
      <label className="ft-field">Near (optional)
        <input value={context.location ?? ''} maxLength={120} placeholder="A neighborhood or city"
          onChange={event => set({ location: event.target.value })} />
      </label>
      {extra > 0 && <Button className="ghost" onClick={() => onChange({ window: context.window, energy: context.energy, activity: context.activity })}>
        Clear filters</Button>}
    </div>}
  </section>
}

function Choice({ legend, value, options, onChange }: {
  legend: string; value: string; options: [string, string][]; onChange: (value: string) => void
}) {
  const name = useId()
  return <fieldset className="ft-choice">
    <legend>{legend}</legend>
    {options.map(([option, label]) => <label key={option}>
      <input type="radio" name={name} value={option} checked={value === option} onChange={() => onChange(option)} />{label}
    </label>)}
  </fieldset>
}
