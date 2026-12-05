import { describe, expect, it, vi } from 'vitest'
import SetupLanguageSwitcher from '../../resources/js/views/setup-language-switcher.vue'
import { makeScreen, mountInScreen } from './support/screen'

/**
 * SecurityHardeningTest asserted that the Blade switcher wrote a language code
 * into its wire:click as a JavaScript literal. The Vue switcher hands the code
 * to the action as a value, so a quote in the code stays a quote.
 */
describe('setup-language-switcher', () => {
    it('passes a language code with a quote to setLanguage unchanged', async () => {
        const screen = makeScreen({ languages: [{ code: 'en', name: 'English' }, { code: "x'y", name: 'Deutsch' }] }, { selectedCode: 'en' })
        const call = vi.spyOn(screen, 'call').mockResolvedValue(undefined)
        const wrapper = mountInScreen(SetupLanguageSwitcher, {}, screen)

        const buttons = wrapper.findAll('button')
        expect(buttons.map((button) => button.text())).toEqual(['EN', "X'Y"])

        await buttons[1].trigger('click')
        expect(call).toHaveBeenCalledWith('setLanguage', "x'y")
    })
})
