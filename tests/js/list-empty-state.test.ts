import { afterEach, describe, expect, it } from 'vitest'
import { mountList, tableList } from './support/list-harness'

/*
 | The markup half of SetupCollectionsTest's empty-state case: a table list
 | without rows shows the "No entries yet" hint and offers the presented
 | primary action, which runs listAction(null, …) like the header button.
 */

afterEach(() => {
    document.body.innerHTML = ''
})

describe('empty table list', () => {
    const emptyAction = { index: null, label: 'Neuer Eintrag', heroicon: null, target: { kind: 'method', method: 'listAction', params: [null, []] } }

    it('renders the empty hint and the primary action as a create button', async () => {
        const { wrapper, calls } = mountList(tableList({ rows: [], rowCount: 0, emptyAction } as any))

        expect(wrapper.text()).toContain('No entries yet')

        const button = wrapper.findAll('button').find((candidate) => candidate.text() === 'Neuer Eintrag')
        expect(button).toBeDefined()

        await button!.trigger('click')
        expect(calls).toContainEqual(['listAction', null, []])
    })

    it('renders no create button without a presented action', () => {
        const { wrapper } = mountList(tableList({ rows: [], rowCount: 0, emptyAction: null }))

        expect(wrapper.text()).toContain('No entries yet')
        expect(wrapper.findAll('button').some((candidate) => candidate.text() === 'Neuer Eintrag')).toBe(false)
    })
})
