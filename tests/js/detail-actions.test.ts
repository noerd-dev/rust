import { describe, expect, it } from 'vitest'
import DetailActions from '../../resources/js/components/detail/DetailActions.vue'
import { makeScreen, mountInScreen } from './support/screen'

/**
 * The markup of x-noerd::detail-actions (DetailActionsTest asserted it on the
 * Blade output): buttons for method/modal actions, links for url actions, the
 * loading swap and the x-show of the bar.
 */
const base = { heroicon: null, show: null, url: null, newTab: true, modal: null, method: null, params: [], confirm: null, loading: null, buttonClasses: null }

describe('DetailActions', () => {
    it('renders a button for a method action', () => {
        const wrapper = mountInScreen(DetailActions, { actions: [{ ...base, label: 'Do Thing', method: 'doThing' }] })

        expect(wrapper.find('button').text()).toBe('Do Thing')
        expect(wrapper.find('a').exists()).toBe(false)
    })

    it('sizes the buttons by the theme and keeps them rounded', () => {
        const wrapper = mountInScreen(DetailActions, {
            actions: [
                { ...base, label: 'Default', method: 'a' },
                { ...base, label: 'Themed', method: 'b', buttonClasses: 'px-4 py-2 text-sm' },
            ],
        })
        const [plain, themed] = wrapper.findAll('button')

        expect(plain.classes()).toEqual(expect.arrayContaining(['px-2.5', 'text-xs', 'rounded-md']))
        expect(themed.classes()).toEqual(expect.arrayContaining(['px-4', 'text-sm', 'rounded-md']))
    })

    it('renders a url action as a new-tab link with rel noopener', () => {
        const wrapper = mountInScreen(DetailActions, { actions: [{ ...base, label: 'Open Table', url: 'https://example.test/t/abc' }] })
        const link = wrapper.find('a')

        expect(link.attributes('href')).toBe('https://example.test/t/abc')
        expect(link.attributes('target')).toBe('_blank')
        expect(link.attributes('rel')).toBe('noopener')
    })

    it('keeps a url action in the same tab when newTab is false', () => {
        const wrapper = mountInScreen(DetailActions, { actions: [{ ...base, label: 'Same Tab', url: '/docs', newTab: false }] })

        expect(wrapper.find('a').attributes('target')).toBeUndefined()
    })

    it('swaps the label for the loading text and disables the button while the method runs', async () => {
        const screen = makeScreen()
        const wrapper = mountInScreen(DetailActions, { actions: [{ ...base, label: 'Resend', method: 'sendOrderMail', loading: 'Sending...' }] }, screen)

        expect(wrapper.find('button').text()).toBe('Resend')
        screen.loadingTargets.add('sendOrderMail')
        await wrapper.vm.$nextTick()

        expect(wrapper.find('button').text()).toBe('Sending...')
        expect(wrapper.find('button').attributes('disabled')).toBeDefined()
    })

    it('shows a conditional action only while its condition holds', async () => {
        const screen = makeScreen({ hasAccount: false })
        const wrapper = mountInScreen(DetailActions, {
            actions: [
                { ...base, label: 'Login', method: 'loginAsCustomer', show: [{ path: 'hasAccount', value: null, negate: false }] },
                { ...base, label: 'Always', method: 'always' },
            ],
        }, screen, { attachTo: document.body })

        const [conditional, always] = wrapper.findAll('button')
        expect(conditional.isVisible()).toBe(false)
        expect(always.isVisible()).toBe(true)

        screen.state.hasAccount = true
        await wrapper.vm.$nextTick()
        expect(conditional.isVisible()).toBe(true)
        wrapper.unmount()
    })

    it('hides the whole bar when every action is conditional and none holds', async () => {
        const screen = makeScreen({ flagA: false, flagB: false })
        const wrapper = mountInScreen(DetailActions, {
            actions: [
                { ...base, label: 'A', method: 'a', show: [{ path: 'flagA', value: null, negate: false }] },
                { ...base, label: 'B', method: 'b', show: [{ path: 'flagB', value: null, negate: false }] },
            ],
        }, screen, { attachTo: document.body })

        expect(wrapper.find('div').isVisible()).toBe(false)

        screen.state.flagB = true
        await wrapper.vm.$nextTick()
        expect(wrapper.find('div').isVisible()).toBe(true)
        wrapper.unmount()
    })
})
