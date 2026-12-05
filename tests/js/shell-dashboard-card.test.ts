import { describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import DashboardCard from '../../resources/js/components/detail/DashboardCard.vue'

/*
 | Ported from tests/Components/DashboardCardTest.php: the value is formatted
 | on the server (DashboardCardValue::format(), asserted there); the card shows
 | it as is and escapes it.
 */

describe('dashboard card', () => {
    it('renders the value it is given as is', () => {
        const html = mount(DashboardCard, { props: { title: 'Balance', value: '€ 38,50' } }).html()

        expect(html).toContain('€ 38,50')
        expect(html).toContain('Balance')
    })

    it('escapes a string value', () => {
        const html = mount(DashboardCard, { props: { title: 'Balance', value: '<b>x</b>' } }).html()

        expect(html).not.toContain('<b>x</b>')
        expect(html).toContain('&lt;b&gt;x&lt;/b&gt;')
    })

    it('renders no value line without a value', () => {
        const wrapper = mount(DashboardCard, { props: { title: 'Orders' } })

        expect(wrapper.find('.text-2xl').exists()).toBe(false)
    })
})
