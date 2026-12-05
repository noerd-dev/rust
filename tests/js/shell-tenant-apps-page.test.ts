import { describe, expect, it } from 'vitest'
import TenantAppsPage from '../../resources/js/views/tenant-apps-page.vue'
import { makeScreen, mountInScreen } from './support/screen'

/*
 | Ported from tests/Feature/TenantAppsListTest.php: whether apps may be
 | assigned is the server's decision (canAssignApps, asserted there); the hint
 | a tenant admin reads instead is drawn here.
 */

const assignedApps = [{ id: 1, title: 'App A', icon: 'heroicon:outline:squares-2x2', name: 'APP_A', is_hidden: false }]

describe('tenant apps page', () => {
    it('tells a tenant admin that only a super admin assigns apps', () => {
        const wrapper = mountInScreen(TenantAppsPage, {}, makeScreen({ assignedApps, availableApps: [] }, { canAssignApps: false }))

        expect(wrapper.text()).toContain('Only a super admin can assign or remove apps.')
    })

    it('shows no such hint to a super admin', () => {
        const wrapper = mountInScreen(TenantAppsPage, {}, makeScreen({ assignedApps, availableApps: [] }, { canAssignApps: true }))

        expect(wrapper.text()).not.toContain('Only a super admin can assign or remove apps.')
    })
})
