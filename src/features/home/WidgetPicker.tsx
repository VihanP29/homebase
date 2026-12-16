import { useState } from 'react'
import { Button } from '../../components/ui'
import { widgetTypes, type RegisteredWidget } from '../../widgets/catalog'
import { categoryLabels, type WidgetCategory } from '../../widgets/registry'

/** Picker over registered widget types only, filtered by search and category. */
export function pickerMatches(types: readonly RegisteredWidget[], search: string, category: WidgetCategory | 'all') {
  const terms = search.trim().toLowerCase().split(/\s+/).filter(Boolean)
  return types.filter(type => (category === 'all' || type.category === category)
    && terms.every(term => `${type.title} ${type.description} ${categoryLabels[type.category]}`.toLowerCase().includes(term)))
}

export function WidgetPicker({ onAdd, disabled, onClose }: { onAdd: (type: RegisteredWidget) => void; disabled: boolean; onClose: () => void }) {
  const [search, setSearch] = useState('')
  const [category, setCategory] = useState<WidgetCategory | 'all'>('all')
  const categories = [...new Set(widgetTypes.map(type => type.category))]
  const shown = pickerMatches(widgetTypes, search, category)
  return <aside className="home-picker card" aria-label="Add widget">
    <div className="home-picker-head">
      <h2>Add widget</h2>
      <Button className="home-icon" aria-label="Close widget picker" onClick={onClose}>×</Button>
    </div>
    <input type="search" aria-label="Search widgets" placeholder="Search widgets…" value={search}
      onChange={event => setSearch(event.target.value)} />
    <div className="filter-bar home-chips" role="group" aria-label="Widget categories">
      <Button aria-pressed={category === 'all'} onClick={() => setCategory('all')}>All</Button>
      {categories.map(item => <Button key={item} aria-pressed={category === item} onClick={() => setCategory(item)}>
        {categoryLabels[item]}</Button>)}
    </div>
    {shown.length === 0 ? <p className="muted">No widgets match. Try another search or category.</p>
      : <ul className="home-picker-list">
        {shown.map(type => <li key={type.id}>
          <span className="home-picker-glyph" aria-hidden="true">{type.glyph}</span>
          <span className="home-picker-text"><strong>{type.title}</strong><span className="muted small">{type.description}</span></span>
          <Button className="home-icon" aria-label={`Add ${type.title}`} disabled={disabled} onClick={() => onAdd(type)}>+</Button>
        </li>)}
      </ul>}
  </aside>
}
