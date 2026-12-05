import { beforeEach, describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'

/*
 | Ported from tests/Feature/NavigationModalRouteTest.php: the server resolves
 | an entry's targets (SidebarNavigationElement::resolve(), asserted there);
 | here the entry and its "+" button open exactly those targets — a route modal
 | with the component as fallback, a component modal, or a plain link.
 */

const modalHost = vi.hoisted(() => ({ modal: vi.fn(), modalRoute: vi.fn() }))
vi.mock('../../resources/js/runtime/modal-host', () => modalHost)

const { default: NavigationElement } = await import('../../resources/js/components/layout/NavigationElement.vue')

function entry(overrides: Record<string, unknown> = {}) {
    return {
        title: 'Accounts',
        heroicon: null,
        external: false,
        hasTarget: true,
        isActive: false,
        href: '/zz-nav-accounts',
        isLink: false,
        modalRoute: null,
        modalComponent: null,
        arguments: {},
        newRoute: null,
        newComponent: null,
        newArguments: {},
        newSize: null,
        key: 'zz.nav.accounts',
        ...overrides,
    }
}

function render(overrides: Record<string, unknown> = {}) {
    return mount(NavigationElement, { props: { entry: entry(overrides) as never } })
}

beforeEach(() => {
    modalHost.modal.mockReset()
    modalHost.modalRoute.mockReset()
})

describe('navigation entry', () => {
    it('opens the + button as a route modal with the component as fallback', async () => {
        const wrapper = render({ newRoute: 'zz.nav.account.detail', newComponent: 'zz::account-detail' })

        await wrapper.get('button[aria-label="New Entry"]').trigger('click')

        expect(modalHost.modalRoute).toHaveBeenCalledWith('zz.nav.account.detail', {}, { size: null, fallbackComponent: 'zz::account-detail' })
        expect(modalHost.modal).not.toHaveBeenCalled()
    })

    it('keeps the + button on a component modal without a route', async () => {
        const wrapper = render({ newComponent: 'zz::account-detail' })

        await wrapper.get('button[aria-label="New Entry"]').trigger('click')

        expect(modalHost.modal).toHaveBeenCalledWith('zz::account-detail', {}, { size: null })
        expect(modalHost.modalRoute).not.toHaveBeenCalled()
    })

    it('opens the + button of a quickCreate entry in the narrow panel', async () => {
        const wrapper = render({ newRoute: 'zz.nav.account.detail', newSize: 'narrow', newArguments: { modelId: null, quickCreate: true } })

        await wrapper.get('button[aria-label="New Entry"]').trigger('click')

        expect(modalHost.modalRoute).toHaveBeenCalledWith(
            'zz.nav.account.detail',
            { modelId: null, quickCreate: true },
            { size: 'narrow', fallbackComponent: null },
        )
    })

    it('opens a modalRoute entry as a modal instead of a navigate link', async () => {
        const wrapper = render({ href: null, modalRoute: 'zz.nav.accounts' })

        expect(wrapper.find('a').exists()).toBe(false)
        await wrapper.get('button').trigger('click')

        expect(modalHost.modalRoute).toHaveBeenCalledWith('zz.nav.accounts', {}, { fallbackComponent: null })
    })

    it('passes the entry arguments to the component modal it opens', async () => {
        const wrapper = render({ href: null, modalComponent: 'zz::accounts-list', arguments: { accountType: 'vip' } })

        await wrapper.get('button').trigger('click')

        expect(modalHost.modal).toHaveBeenCalledWith('zz::accounts-list', { accountType: 'vip' })
    })

    it('renders a plain route entry as a navigate link without any modal or + button', () => {
        const wrapper = render()

        expect(wrapper.get('a').attributes('href')).toBe('/zz-nav-accounts')
        expect(wrapper.find('button').exists()).toBe(false)
    })
})
