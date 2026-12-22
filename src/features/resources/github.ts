/** Recognize direct GitHub repository links without a provider account or request. */
export function githubRepository(value: string | null) {
  if (!value) return null
  let url: URL
  try { url = new URL(value) } catch { return null }
  if (url.protocol !== 'https:' || url.hostname !== 'github.com' || url.port || url.username || url.password) return null

  const [owner, repository, section, number] = url.pathname.slice(1).split('/')
  if (!owner || !repository || !/^[a-z0-9](?:[a-z0-9-]{0,37}[a-z0-9])?$/i.test(owner)
    || !/^[a-z0-9_][a-z0-9_.-]{0,99}$/i.test(repository)) return null

  const reserved = ['about', 'apps', 'collections', 'contact', 'customer-stories', 'enterprise',
    'events', 'explore', 'features', 'issues', 'login', 'marketplace', 'new', 'notifications',
    'orgs', 'pricing', 'pulls', 'search', 'security', 'settings', 'site', 'sponsors', 'topics', 'trending', 'users']
  if (reserved.includes(owner.toLowerCase())) return null

  const name = owner + '/' + repository
  const root = 'https://github.com/' + name
  const issue = /^\d{1,10}$/.test(number ?? '') && section === 'issues'
  const pull = /^\d{1,10}$/.test(number ?? '') && section === 'pull'
  return {
    name, root, issues: root + '/issues', pulls: root + '/pulls',
    label: issue ? 'GitHub issue #' + number : pull ? 'GitHub pull request #' + number : 'GitHub repository',
  }
}
