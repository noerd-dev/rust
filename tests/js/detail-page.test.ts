import { describe, expect, it } from 'vitest'
import DetailPage from '../../resources/js/components/detail/DetailPage.vue'
import NoerdList from '../../resources/js/components/list/NoerdList.vue'
import { makeScreen, mountInScreen } from './support/screen'

/**
 * The page chrome (x-noerd::page): the automatic detail-actions bar and its
 * opt-out (PageAutoDetailActionsTest), the disableModal breakout of a list page
 * (PageDisableModalTest).
 */
const action = { label: 'Synthetic Probe Action', heroicon: null, show: null, url: null, newTab: true, modal: null, method: 'doProbe', params: [], confirm: null, loading: null, buttonClasses: null }

function chrome(overrides: Record<string, unknown> = {}) {
    return {
        id: 'test-screen', embedded: false, disableModal: false, objectReadBlocked: false, quickCreate: false, modelId: null,
        canSave: true, canDelete: true, canWrite: true, canCreate: true, shortcuts: {}, deleteMessage: '', theme: 'default',
        buttonClasses: null, modalTitle: '', showDelete: false, showSave: true, deleteLabel: null, actions: [action], ...overrides,
    }
}

describe('DetailPage', () => {
    it('renders the YAML actions bar automatically', () => {
        const wrapper = mountInScreen(DetailPage, { chrome: chrome() }, makeScreen())

        expect(wrapper.findAll('button').map((button) => button.text())).toEqual(['Synthetic Probe Action'])
    })

    it('renders no bar when the view opts out', () => {
        const wrapper = mountInScreen(DetailPage, { chrome: chrome(), detailActions: false }, makeScreen())

        expect(wrapper.find('button').exists()).toBe(false)
    })

    it('renders only its body when embedded', () => {
        const wrapper = mountInScreen(DetailPage, { chrome: chrome({ embedded: true }) }, makeScreen())

        expect(wrapper.find('button').exists()).toBe(false)
    })
})

describe('list page disableModal', () => {
    const list = (disableModal: boolean) => ({ list: { listId: 'l', disableModal, objectAccessDenied: false, compact: false, mode: 'table', header: null, columns: [], rows: [] } })

    it('breaks out of the surrounding padding only with disableModal', () => {
        const breakout = mountInScreen(NoerdList, { showList: false }, makeScreen({}, list(true)))
        const plain = mountInScreen(NoerdList, { showList: false }, makeScreen({}, list(false)))

        expect(breakout.find('div').classes()).toContain('-mx-(--noerd-page-inset)')
        expect(plain.find('div').classes()).not.toContain('-mx-(--noerd-page-inset)')
    })
})
