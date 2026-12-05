import { beforeEach, describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'

/*
 | Ported from tests/Feature/TabModalRouteTest.php: the tab bar's data comes
 | from DetailPresenter::tabs() (asserted there); Tabs.vue / Tab.vue draw it —
 | the $modalRoute / $modal click, one content span for every tab variant, the
 | modal icon after the label and no external-link affordance on a modal tab.
 */

const modalHost = vi.hoisted(() => ({ modal: vi.fn(), modalRoute: vi.fn() }))
vi.mock('../../resources/js/runtime/modal-host', () => modalHost)

const { default: Tabs } = await import('../../resources/js/components/detail/Tabs.vue')

const panelTab = { kind: 'panel', label: 'General', show: null, number: 1 }
const routeTab = { kind: 'route', label: 'Overview', show: null, href: '/zz-tab-page', active: false }
const componentTab = { kind: 'modal', label: 'Related Records', show: null, modalRoute: null, modalComponent: 'zz::records-list', arguments: { resource: 'Zz\\Models\\Record', modelId: 42 }, href: null }
const routeModalTab = { kind: 'modal', label: 'Related Record', show: null, modalRoute: 'zz.tab.record', modalComponent: 'zz::record-detail', arguments: { modelId: 42 }, href: '/zz-tab-record/42' }

function render(tabs: unknown[]) {
    return mount(Tabs, { props: { tabs: tabs as never } })
}

beforeEach(() => {
    modalHost.modal.mockReset()
    modalHost.modalRoute.mockReset()
})

describe('tab bar', () => {
    it('opens a modalRoute tab as a route modal from its full-page link, with the component as fallback', async () => {
        const wrapper = render([routeModalTab])
        const link = wrapper.get('a')

        expect(link.attributes('href')).toBe('/zz-tab-record/42')
        await link.trigger('click')

        expect(modalHost.modalRoute).toHaveBeenCalledWith('zz.tab.record', { modelId: 42 }, expect.objectContaining({ fallbackComponent: 'zz::record-detail' }))
        expect(modalHost.modal).not.toHaveBeenCalled()
    })

    it('leaves a cmd/ctrl-click on a modal tab to the browser', async () => {
        const wrapper = render([routeModalTab])
        await wrapper.get('a').trigger('click', { metaKey: true })

        expect(modalHost.modalRoute).not.toHaveBeenCalled()
    })

    it('opens a component tab as a component modal without an href', async () => {
        const wrapper = render([componentTab])

        expect(wrapper.find('a').exists()).toBe(false)
        await wrapper.get('button').trigger('click')

        expect(modalHost.modal).toHaveBeenCalledWith('zz::records-list', { resource: 'Zz\\Models\\Record', modelId: 42 }, expect.anything())
        expect(modalHost.modalRoute).not.toHaveBeenCalled()
    })

    it('switches the panel of a numbered tab instead of opening anything', async () => {
        const wrapper = render([panelTab, { ...panelTab, label: 'Second', number: 2 }])
        const second = wrapper.findAll('button[role="tab"]')[1]

        await second.trigger('click')

        expect(second.attributes('aria-selected')).toBe('true')
        expect(modalHost.modal).not.toHaveBeenCalled()
        expect(modalHost.modalRoute).not.toHaveBeenCalled()
    })

    it('gives every tab variant the same content span so the underlines share the rail', () => {
        const wrapper = render([panelTab, routeTab, componentTab])
        const spans = wrapper.findAll('span.group.inline-flex').map((span) => span.attributes('class'))

        expect(spans).toHaveLength(3)
        expect(new Set(spans).size).toBe(1)
        expect(spans[0]).toContain('border-b-2 border-transparent')
    })

    it('marks tabs that open their own modal with an icon after the label', () => {
        const html = render([componentTab, routeModalTab]).html()

        expect(html.match(/data-modal-tab-icon/g)).toHaveLength(2)
        expect(html).toContain('<svg')
        expect(html.indexOf('Related Records')).toBeLessThan(html.indexOf('data-modal-tab-icon'))

        expect(render([panelTab, routeTab]).html()).not.toContain('data-modal-tab-icon')
    })

    it('gives a modal tab no external-link affordance', () => {
        const html = render([routeModalTab]).html()

        expect(html).not.toContain('target="_blank"')
        expect(html).not.toContain('Open in new tab')
    })
})
