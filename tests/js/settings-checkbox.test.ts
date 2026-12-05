import { describe, expect, it } from 'vitest'
import SettingsCheckbox from '../../resources/js/fields/themes/settings/checkbox.vue'
import { makeScreen, mountInScreen } from './support/screen'

/**
 * The checkbox element of the settings theme (SettingsPageTraitTest asserted
 * it on the Blade output): a yes/no setting renders as a switch bound to its
 * field, the helpText written out as the description — not a plain checkbox
 * with a tooltip.
 */
describe('settings theme checkbox', () => {
    const field = { name: 'detailData.zz_enabled', label: 'Zz Enable Feature', type: 'checkbox', helpText: 'Zz explains what the switch does.' }

    it('renders a switch with its help text written out', () => {
        const wrapper = mountInScreen(SettingsCheckbox, { field }, makeScreen({ detailData: { zz_enabled: false } }))

        const input = wrapper.find('input')
        expect(input.attributes('role')).toBe('switch')
        expect(input.attributes('id')).toBe('detailData.zz_enabled')
        expect(wrapper.text()).toContain('Zz Enable Feature')
        expect(wrapper.text()).toContain('Zz explains what the switch does.')
        expect(wrapper.find('input.text-brand-primary').exists()).toBe(false)
    })

    it('writes the switch state into its field', async () => {
        const screen = makeScreen({ detailData: { zz_enabled: false } })
        const wrapper = mountInScreen(SettingsCheckbox, { field }, screen)

        await wrapper.find('input').setValue(true)

        expect(screen.get('detailData.zz_enabled')).toBeTruthy()
    })
})
