import { describe, expect, it } from 'vitest'
import { reactive } from 'vue'
import { ScreenInstance, type ScreenPayload } from '../../resources/js/runtime/screen'

function payload(state: Record<string, any>): ScreenPayload {
    return {
        id: 's1', name: 'zz', view: 'zz', layout: 'app', title: null, state, path: '/zz', props: {},
        errors: {}, events: [], listeners: [], url: {},
    }
}

describe('ScreenInstance state', () => {
    // A page screen arrives inside the reactive Inertia page props.
    it('accepts a payload that lives inside reactive page props', () => {
        const page = reactive({ screen: payload({ detailData: { name: 'Erika', tags: ['a'] } }) })

        const screen = new ScreenInstance(page.screen)
        screen.set('detailData.name', 'Max')

        expect(screen.get('detailData.name')).toBe('Max')
        // The copy is detached: the page props keep the server state.
        expect(page.screen.state.detailData.name).toBe('Erika')
        screen.destroy()
    })

    // PHP sends an empty array as `[]`: a field typed into a new record must still be posted.
    it('posts a named key written into an empty list', () => {
        const screen = new ScreenInstance(payload({ detailData: [], tags: [] }))
        screen.set('detailData.name', 'Max')
        screen.set('tags.0', 'a')

        expect(JSON.parse(JSON.stringify(screen.state))).toEqual({ detailData: { name: 'Max' }, tags: ['a'] })
        screen.destroy()
    })
})
