// Owner: Agent Q (M5). The review's sections (PROJECT_BRIEF §17). A draft
// shows live data with actions (reschedule a task's planned date, archive a
// capture or an Explore item) and lets the user skip or include sections; a
// completed review shows its frozen snapshot read-only.
import type { ReactNode } from 'react'
import { entityRoutes } from '../search/palette'
import { financeMoney } from '../finance/format'
import { href } from '../../app/routes'
import { Button, Card } from '../../components/ui'
import type { Listed, Review, Section, TaskLine, WeekData } from './contracts'
import { sections } from './contracts'
import { nextMonday, reviewMessage, sectionHints, sectionLabels, shortDate, toggleSection } from './logic'
import { useArchiveFromReview, useEditReview, useRescheduleTask } from './query'

function Group<T>({ title, list, empty, render }: {
  title: string; list: Listed<T> | T[]; empty: string; render: (item: T) => ReactNode
}) {
  const items = Array.isArray(list) ? list : list.items
  const total = Array.isArray(list) ? list.length : list.total
  return <div className="reset-group">
    <h3>{title}{total > 0 && <span className="muted"> · {total}</span>}</h3>
    {items.length === 0 ? <p className="muted small">{empty}</p> : <ul className="reset-list">{items.map(render)}</ul>}
    {total > items.length && <p className="reset-more">{total - items.length} more not shown</p>}
  </div>
}

function TaskRow({ task, review, actions }: { task: TaskLine; review: Review; actions: boolean }) {
  const reschedule = useRescheduleTask()
  const week = review.weekEnd
  const target = nextMonday(week)
  return <li className="reset-row">
    <a className="reset-row-title" href={href('tasks', task.id)}>{task.title}</a>
    {task.dueDate && <span className="chip">Due {shortDate(task.dueDate)}</span>}
    {task.plannedDate && !task.dueDate && <span className="chip">Planned {shortDate(task.plannedDate)}</span>}
    {actions && <span className="reset-row-tools">
      <Button disabled={reschedule.isPending || task.plannedDate === target} title="Changes the planned date only"
        onClick={() => reschedule.mutate({ reviewId: review.id, taskId: task.id, expectedRevision: task.revision, plannedDate: target })}>
        Plan {shortDate(target)}</Button>
      {task.plannedDate && <Button disabled={reschedule.isPending}
        onClick={() => reschedule.mutate({ reviewId: review.id, taskId: task.id, expectedRevision: task.revision, plannedDate: null })}>
        Unplan</Button>}
    </span>}
    {reschedule.error && <span className="small" role="alert">{reviewMessage(reschedule.error)}</span>}
  </li>
}

function ArchiveButton({ kind, review, id, revision, title }: {
  kind: 'capture' | 'explore'; review: Review; id: string; revision: number; title: string
}) {
  const archive = useArchiveFromReview(kind)
  return <>
    <Button aria-label={`Archive ${title}`} disabled={archive.isPending}
      onClick={() => archive.mutate({ reviewId: review.id, id, expectedRevision: revision })}>Archive</Button>
    {archive.error && <span className="small" role="alert">{reviewMessage(archive.error)}</span>}
  </>
}

function Body({ section, week, review, actions }: { section: Section; week: WeekData; review: Review; actions: boolean }) {
  switch (section) {
    case 'responsibilities': {
      const data = week.responsibilities!
      return <>
        <Group title="Completed" list={data.completed} empty="No tasks completed this week."
          render={task => <li key={task.id} className="reset-row done"><span className="reset-row-title">{task.title}</span>
            {task.projectName && <span className="chip">{task.projectName}</span>}</li>} />
        <Group title="Unfinished" list={data.unfinished} empty="Nothing planned is left over."
          render={task => <TaskRow key={task.id} task={task} review={review} actions={actions} />} />
        <Group title="Overdue" list={data.overdue} empty="Nothing overdue."
          render={task => <TaskRow key={task.id} task={task} review={review} actions={actions} />} />
        <Group title="Upcoming deadlines" list={data.upcoming} empty="No deadlines in the next seven days."
          render={task => <TaskRow key={task.id} task={task} review={review} actions={actions} />} />
        {data.areasNeedingAttention.length > 0 && <Group title="Areas needing attention" list={data.areasNeedingAttention} empty=""
          render={area => <li key={area.areaId}>{area.name} <span className="muted">· {area.overdue} overdue</span></li>} />}
      </>
    }
    case 'projects': {
      const data = week.projects!
      return <>
        <Group title="Milestones reached" list={data.milestonesReached} empty="No milestones reached this week."
          render={line => <li key={line.id}><a href={href('projects', line.projectId)}>{line.title}</a>
            <span className="muted"> · {line.projectName}</span></li>} />
        <Group title="Worked on" list={data.workedOn} empty="No project work recorded this week."
          render={line => <li key={line.id}><a href={href('projects', line.id)}>{line.name}</a>
            {line.tasksCompleted > 0 && <span className="muted"> · {line.tasksCompleted} done</span>}</li>} />
        <Group title="Inactive for two weeks" list={data.inactive} empty="Every active project saw recent work."
          render={line => <li key={line.id}><a href={href('projects', line.id)}>{line.name}</a>
            <span className="muted"> · prioritize or pause it</span></li>} />
        <Group title="Next actions" list={data.nextActions} empty="No open next actions."
          render={line => <li key={line.taskId}><a href={href('tasks', line.taskId)}>{line.title}</a>
            <span className="muted"> · {line.projectName}</span></li>} />
      </>
    }
    case 'learning': {
      const data = week.learning!
      return <>
        <Group title="Sessions" list={data.sessions} empty="No learning sessions this week."
          render={line => <li key={line.id}>{line.topicTitle} <span className="muted">· {line.minutes} min</span></li>} />
        <Group title="Topics explored" list={data.topicsExplored} empty="No topics explored."
          render={line => <li key={line.id}><a href={href('learning', line.id)}>{line.title}</a></li>} />
        <Group title="Resources consumed" list={data.resourcesConsumed} empty="No resources finished."
          render={line => <li key={line.id}><a href={href('library', line.id)}>{line.title}</a></li>} />
        <Group title="Topics to continue" list={data.topicsToContinue} empty="Nothing in progress."
          render={line => <li key={line.id}><a href={href('learning', line.id)}>{line.title}</a></li>} />
      </>
    }
    case 'personal': {
      const data = week.personal!
      return <>
        <Group title="Saved this week" list={data.savedExplore} empty="Nothing new saved in Explore."
          render={line => <li key={line.id} className="reset-row">
            <a className="reset-row-title" href={href('explore', line.id)}>{line.title}</a>
            {actions && <ArchiveButton kind="explore" review={review} id={line.id} revision={line.revision} title={line.title} />}
          </li>} />
        <Group title="Reminders" list={data.reminders} empty="No reminders in the next seven days."
          render={line => <li key={line.id}>{line.title}</li>} />
        <Group title="Upcoming appointments" list={data.upcomingEvents} empty="No events in the next seven days."
          render={line => <li key={`${line.eventId}:${line.startDate}`}>{line.title}
            <span className="muted"> · {shortDate(line.startDate)}{line.startTime && !line.allDay ? ` ${line.startTime}` : ''}</span></li>} />
        {data.shopping && <Group title="Shopping needs" list={data.shopping} empty="Nothing on the list."
          render={item => <li key={item.id} className="reset-row">
            <a className="reset-row-title" href={href('shopping', 'item/' + item.id)}>{item.name}</a>
            <span>{item.quantity} {item.unit}</span>
          </li>} />}
      </>
    }
    case 'inbox': {
      const data = week.inbox!
      return <>
        <Group title="Uncategorized captures" list={data.open} empty="The Inbox is clear."
          render={line => <li key={line.id} className="reset-row">
            <a className="reset-row-title" href={href('inbox', line.id)}>{line.title}</a>
            {line.forgotten && <span className="chip">Waiting 2+ weeks</span>}
            {actions && <ArchiveButton kind="capture" review={review} id={line.id} revision={line.revision} title={line.title} />}
          </li>} />
        <Group title="Forgotten saved items" list={data.rediscover} empty="Nothing forgotten to resurface."
          render={line => {
            const route = Object.hasOwn(entityRoutes, line.entityType) ? entityRoutes[line.entityType] : undefined
            return <li key={`${line.entityType}:${line.entityId}`}>
              {route ? <a href={href(route.route, route.param?.(line.entityId) ?? line.entityId)}>{line.title}</a> : line.title}
              {line.why && <span className="muted"> · {line.why}</span>}
            </li>
          }} />
      </>
    }
    case 'finances': {
      const data = week.finances!
      if (!data.available) return <p className="muted">This review predates finance tracking.</p>
      return <>
        <Group title="Weekly spending" list={data.spending} empty="No expenses recorded this week."
          render={s => <li key={s.currency}>{financeMoney(s.amountMinor, s.currency)}</li>} />
        <Group title="Monthly budgets" list={data.budgets} empty="No budget set for this period."
          render={b => <li key={[b.month, b.currency, b.category].join('/')}>
            {b.month} · {b.category ?? 'All expenses'} · {financeMoney(b.remainingMinor, b.currency)} left of {financeMoney(b.amountMinor, b.currency)}
          </li>} />
        {data.bills && <Group title="Bills due or overdue" list={data.bills} empty="No bills due in the next seven days."
          render={bill => <li key={bill.id} className="reset-row">
            <a className="reset-row-title" href={href('finances', 'bill/' + bill.id)}>{bill.name}</a>
            <span>{shortDate(bill.due)} · {financeMoney(bill.amountMinor, bill.currency)}</span>
          </li>} />}
        <a href={href('finances', 'budgets')}>Open budgets</a>
      </>
    }
  }
}

export function ReviewSections({ review, week }: { review: Review; week: WeekData }) {
  const edit = useEditReview()
  const draft = review.state === 'draft'
  const toggle = (section: Section) => edit.mutate({
    id: review.id, expectedRevision: review.revision, skippedSections: toggleSection(review.skippedSections, section),
  })
  return <div className="reset-sections">
    {sections.map(section => {
      const skipped = review.skippedSections.includes(section) || week[section] === null
      return <Card key={section} className={`reset-section${skipped ? ' skipped' : ''}`}>
        <header>
          <div>
            <h2 id={`reset-${section}`}>{sectionLabels[section]}</h2>
            <p className="muted small">{skipped ? (draft ? 'Skipped this week.' : 'Skipped in this review.') : sectionHints[section]}</p>
          </div>
          {draft && <Button aria-describedby={`reset-${section}`} disabled={edit.isPending} onClick={() => toggle(section)}>
            {skipped ? 'Include' : 'Skip'}</Button>}
        </header>
        {!skipped && <div className="reset-section-body"><Body section={section} week={week} review={review} actions={draft} /></div>}
      </Card>
    })}
    {edit.error && <p className="notice" role="alert">{reviewMessage(edit.error)}</p>}
  </div>
}
