import { describe, expect, it } from 'vitest'
import { flushPromises } from '@vue/test-utils'
import TiptapEditor from '../../resources/js/components/detail/fields/TiptapEditor.vue'
import TranslatableRichText from '../../resources/js/fields/themes/default/translatable-rich-text.vue'
import { DETAIL_FORM_KEY } from '../../resources/js/composables/useDetailForm'
import { computed } from 'vue'
import { makeScreen, mountInScreen } from './support/screen'

/**
 * The rich-text editor: its placeholder menu (RichTextPlaceholdersTest) and the
 * translatable variant bound to the selected language (TranslatableRichTextTest).
 */
describe('rich text placeholders', () => {
    it('renders the placeholder menu only when the field offers placeholders', async () => {
        const screen = makeScreen({ detailData: { body: '' } })
        const offered = mountInScreen(TiptapEditor, { field: 'detailData.body', placeholders: { '{{name}}': 'Name' } }, screen)
        const none = mountInScreen(TiptapEditor, { field: 'detailData.body' }, screen)
        await flushPromises()

        expect(offered.find('[data-noerd-placeholder-menu]').exists()).toBe(true)
        expect(none.find('[data-noerd-placeholder-menu]').exists()).toBe(false)
    })
})

describe('translatable rich text', () => {
    const mount = (content: Record<string, string>, language: string) =>
        mountInScreen(TranslatableRichText, { field: { name: 'model.content', label: 'Content', type: 'translatableRichText' } }, makeScreen({ model: { content } }), {
            global: { provide: { [DETAIL_FORM_KEY as symbol]: computed(() => ({ currency: { code: 'EUR', symbol: '€', decimal_separator: ',', thousands_separator: '.', symbol_position: 'after' }, language })) } },
        })

    it('edits the content of the selected language', async () => {
        const wrapper = mount({ de: '<p>German content</p>', en: '<p>English content</p>' }, 'de')
        await flushPromises()

        expect(wrapper.html()).toContain('German content')
        expect(wrapper.html()).not.toContain('English content')
    })

    it('starts empty for a language without content', async () => {
        const wrapper = mount({ de: 'German', en: 'English' }, 'fr')
        await flushPromises()

        expect(wrapper.html()).not.toContain('German')
        expect(wrapper.html()).not.toContain('English')
    })
})
