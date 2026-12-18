// Shown on every recommendation surface while recommendations are off (owner: Agent M).
import { href } from '../../app/routes'

export function Disabled() {
  return <div className="ft-calm">
    <p><strong>Recommendations are turned off.</strong></p>
    <p className="muted">Your saved items are all still in Explore, Library and Learning. Turn suggestions back on in
      {' '}<a href={href('settings')}>Settings → Recommendations</a>.</p>
  </div>
}
