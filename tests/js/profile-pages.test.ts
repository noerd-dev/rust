import { describe, expect, it } from 'vitest'
import type { Component } from 'vue'
import ProfilePage from '../../resources/js/views/profile-page.vue'
import ProfileLanguagePage from '../../resources/js/views/profile-language-page.vue'
import ProfileTenantsPage from '../../resources/js/views/profile-tenants-page.vue'
import ProfileDeletePage from '../../resources/js/views/profile-delete-page.vue'
import { makeScreen, mountInScreen } from './support/screen'

/**
 * The chrome of the profile pages (ProfilePageTest asserted it on the Blade
 * output): every page renders the <x-noerd::page> chrome (data-noerd-page)
 * with the screen's title in the header, and every form lands inside the
 * <x-noerd::profile-section> box with its reading width (max-w-xl).
 */
const stubs = { NoerdScreen: { props: ['payload'], template: '<div class="noerd-screen-stub">{{ payload.name }}</div>' } }

const child = (name: string) => ({ name })

const pages: Array<[string, Component, string, Record<string, unknown>]> = [
    ['profile and password', ProfilePage, 'Profile and Password', {
        profileInformation: child('noerd::profile.update-profile-information-form'),
        password: child('noerd::profile.update-password-form'),
    }],
    ['language and locale', ProfileLanguagePage, 'Language and Locale', {
        language: child('noerd::profile.update-language-form'),
        locale: child('noerd::profile.update-locale-form'),
    }],
    ['tenant access', ProfileTenantsPage, 'Tenant Access', { tenantAccess: child('noerd::profile.tenant-access-display-form') }],
    ['delete account', ProfileDeletePage, 'Delete Account', { deleteUser: child('noerd::profile.delete-user-form') }],
]

describe('profile pages', () => {
    it.each(pages)('renders the %s page with its forms inside the shared section chrome', (_label, view, title, props) => {
        const screen = makeScreen({}, props, { title })
        const wrapper = mountInScreen(view, {}, screen, { global: { stubs } })

        expect(wrapper.find('[data-noerd-page]').exists()).toBe(true)
        expect(wrapper.text()).toContain(title)

        const forms = wrapper.findAll('.noerd-screen-stub')
        expect(forms.map((form) => form.text())).toEqual(Object.values(props).map((payload: any) => payload.name))

        for (const form of forms) {
            expect(form.element.closest('.max-w-xl')).not.toBeNull()
        }
    })

    it('leaves the password section out while the password login is off', () => {
        const screen = makeScreen({}, { profileInformation: child('noerd::profile.update-profile-information-form'), password: null }, { title: 'Profile and Password' })
        const wrapper = mountInScreen(ProfilePage, {}, screen, { global: { stubs } })

        expect(wrapper.findAll('.noerd-screen-stub')).toHaveLength(1)
        expect(wrapper.findAll('.max-w-xl')).toHaveLength(1)
    })
})
