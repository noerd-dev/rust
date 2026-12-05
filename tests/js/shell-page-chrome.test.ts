import { describe, expect, it } from 'vitest'
import { defineComponent, h } from 'vue'
import DetailPage from '../../resources/js/components/detail/DetailPage.vue'
import TabContent from '../../resources/js/components/detail/TabContent.vue'
import Tabs from '../../resources/js/components/detail/Tabs.vue'
import { makeScreen, mountInScreen } from './support/screen'

/*
 | Ported from tests/Components/PageChromeLayoutTest.php: the server decides the
 | body padding, the flex column of a tabbed screen and the top gap of a list
 | host's tab bar (asserted there); these components draw them.
 */

const bodyClasses = ['flex-1', 'min-h-0', 'px-6', 'overflow-y-auto']

function chrome(overrides: Record<string, unknown> = {}) {
    return {
        id: 'zz-page',
        embedded: false,
        disableModal: false,
        objectReadBlocked: false,
        quickCreate: false,
        modelId: 1,
        canSave: true,
        canDelete: true,
        canWrite: true,
        canCreate: true,
        shortcuts: {},
        deleteMessage: '',
        theme: 'default',
        buttonClasses: null,
        modalTitle: 'Zz',
        showDelete: false,
        showSave: true,
        deleteLabel: null,
        actions: [],
        ...overrides,
    }
}

function bodyOf(page: Record<string, unknown>, props: Record<string, unknown> = {}): string[] {
    const Host = defineComponent({ setup: () => () => h(DetailPage, props, { default: () => 'Body' }) })
    const wrapper = mountInScreen(Host, {}, makeScreen({ currentTab: 1 }, { page }))
    const body = Array.from(wrapper.element.querySelectorAll('div')).find((element) => bodyClasses.every((name) => element.classList.contains(name)))

    expect(body).toBeDefined()

    return Array.from(body!.classList)
}

describe('page body', () => {
    it('pads the body vertically when the chrome asks for it', () => {
        expect(bodyOf(chrome({ bodyPadding: true, hasCurrentTab: true }))).toEqual(expect.arrayContaining(['pt-6', 'pb-8']))
    })

    it('leaves a list host body unpadded and honours the bodyPadding opt-out', () => {
        expect(bodyOf(chrome({ bodyPadding: false }))).not.toContain('pt-6')
        expect(bodyOf(chrome({ bodyPadding: true }), { bodyPadding: false })).not.toContain('pt-6')
    })

    it('stretches the body into a flex column only for a screen with tabs', () => {
        expect(bodyOf(chrome({ hasCurrentTab: true }))).toEqual(expect.arrayContaining(['flex', 'flex-col']))
        expect(bodyOf(chrome({ hasCurrentTab: false }))).not.toContain('flex-col')
    })
})

describe('tab bar spacing', () => {
    const tabs = [{ kind: 'panel', label: 'First', show: null, number: 1 }]

    it('gives the tab bar of a list host the top gap the page chrome would provide', () => {
        const bar = mountInScreen(Tabs, { tabs, topPadding: true }).get('div')

        expect(bar.classes()).toEqual(expect.arrayContaining(['w-full', 'shrink-0', 'pb-6', 'pt-6']))
    })

    it('does not double the gap inside a padded detail body', () => {
        const form = { quickCreate: false, tabs, panels: [], quickBlock: null, currency: null, language: null }
        const bar = mountInScreen(TabContent, { form, showBlock: false }).get('div.w-full.shrink-0')

        expect(bar.classes()).toContain('pb-6')
        expect(bar.classes()).not.toContain('pt-6')
    })
})

describe('tab panel scrolling', () => {
    it('renders tab panels as individual scroll containers inside an equal-height grid', () => {
        const block = { fields: [] }
        const form = {
            quickCreate: false,
            tabs: [
                { kind: 'panel', label: 'One', show: null, number: 1 },
                { kind: 'panel', label: 'Two', show: null, number: 2 },
            ],
            panels: [
                { number: 1, show: null, block },
                { number: 2, show: null, block },
            ],
            quickBlock: null,
            currency: null,
            language: null,
        }
        const wrapper = mountInScreen(TabContent, { form, showBlock: false }, makeScreen({ currentTab: 1 }))
        const html = wrapper.html()

        expect(wrapper.find('div.grid.min-h-0.grid-rows-1').exists()).toBe(true)
        expect(wrapper.find('div.shrink-0.pb-6').exists()).toBe(true)
        expect(wrapper.findAll('div.min-h-0.overflow-y-auto[data-noerd-tab-panel]')).toHaveLength(2)
        expect(html).toContain('invisible')
        expect(html).toContain('pointer-events-none')
    })
})

/*
 | A tab panel clips at its top edge (overflow-y-auto), so the first quick-create
 | field must never start flush against it — it would lose its top border and its
 | focus ring. Quick create replaces the theme's grid padding with a fixed gap.
 */
describe('quick create spacing', () => {
    it('keeps the first quick-create field clear of the scroll container clip edge', () => {
        const form = { quickCreate: true, tabs: [], panels: [], quickBlock: { fields: [] }, currency: null, language: null }
        const wrapper = mountInScreen(TabContent, { form }, makeScreen({ currentTab: 1 }))
        const classes = wrapper.get('div').classes()

        expect(classes).toContain('[&>div>div]:pt-2')
        expect(classes).not.toContain('[&>div>div]:py-0')
    })
})
