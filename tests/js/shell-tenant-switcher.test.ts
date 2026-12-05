import { describe, expect, it } from 'vitest'
import TenantSwitcher from '../../resources/js/views/layout/tenant-switcher.vue'
import { makeScreen, mountInScreen } from './support/screen'

/*
 | Ported from tests/Feature/TenantSwitcherTest.php: which tenants and entries
 | the switcher offers is decided by the server (TenantSwitcher::present(),
 | asserted there); the markup drawn from it is checked here.
 */

function tenants(count: number): Array<{ id: number; name: string }> {
    return Array.from({ length: count }, (_unused, index) => ({ id: index + 1, name: `Tenant ${index + 1}` }))
}

function mountSwitcher(props: Record<string, unknown>) {
    const screen = makeScreen({}, {
        tenants: tenants(2),
        selectedTenantId: 1,
        currentTenantName: 'Tenant 1',
        canCreateTenant: false,
        createTenantUrl: null,
        showSearch: false,
        ...props,
    })

    return mountInScreen(TenantSwitcher, {}, screen)
}

describe('tenant switcher', () => {
    it('renders the create-tenant entry when the server offers it', () => {
        const wrapper = mountSwitcher({ canCreateTenant: true, createTenantUrl: '/noerd/setup/create-tenant' })

        expect(wrapper.text()).toContain('New Tenant')
    })

    it('renders no create-tenant entry when the server does not offer it', () => {
        expect(mountSwitcher({ canCreateTenant: false }).text()).not.toContain('New Tenant')
    })

    it('renders the autofocused search field and its empty hint when the server asks for the search', () => {
        const wrapper = mountSwitcher({ tenants: tenants(8), showSearch: true })

        expect(wrapper.find('input[type="search"][data-noerd-action-menu-autofocus]').exists()).toBe(true)
        expect(wrapper.html()).toContain('No results found')
    })

    it('renders no search field without the search', () => {
        const wrapper = mountSwitcher({ tenants: tenants(7), showSearch: false })

        expect(wrapper.find('[data-noerd-action-menu-autofocus]').exists()).toBe(false)
        expect(wrapper.html()).not.toContain('No results found')
    })
})

describe('tenant switcher below lg', () => {
    it('keeps the trigger reachable, shrinking its label to the screen reader', () => {
        const html = mountSwitcher({}).html()

        expect(html).not.toContain('hidden lg:flex')
        expect(html).toContain('max-lg:sr-only')
    })
})
