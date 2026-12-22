import { expect, it } from 'vitest'
import { githubRepository } from '../features/resources/github'

it('links directly to a GitHub repository, issues and pull requests without copying query strings', () => {
  expect(githubRepository('https://github.com/example/homebase/pull/42?view=files')).toEqual({
    name: 'example/homebase', root: 'https://github.com/example/homebase',
    issues: 'https://github.com/example/homebase/issues', pulls: 'https://github.com/example/homebase/pulls',
    label: 'GitHub pull request #42',
  })
  expect(githubRepository('https://github.com/example/homebase/issues/9')?.label).toBe('GitHub issue #9')
  for (const url of [
    'https://github.com.evil.example/demo/repo', 'https://user@github.com/demo/repo',
    'https://github.com/settings/profile', 'https://github.com/demo/%2f', 'https://github.com:8080/demo/repo',
    'http://github.com/demo/repo', 'https://gist.github.com/demo/repo', 'https://github.com/demo',
  ]) expect(githubRepository(url)).toBeNull()
})
