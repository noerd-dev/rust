import { beforeAll, describe, expect, it } from 'vitest'
import { h } from 'vue'
import DetailBlock from '../../resources/js/components/detail/DetailBlock.vue'
import DefaultInput from '../../resources/js/fields/themes/default/input.vue'
import { fields } from '../../resources/js/runtime/registry'
import type { BlockData, FieldEntry } from '../../resources/js/components/detail/types'
import { makeScreen, mountInScreen } from './support/screen'

/**
 * noerd::components.detail.block rendered by DetailBlock.vue from the data of
 * DetailPresenter::block() (DetailHighlightTest, HeaderActionsRenderTest,
 * ThemeTest asserted this markup on the Blade output).
 */
beforeAll(() => {
    fields.register('noerd::themes.default.input', DefaultInput)
})

function field(name: string, overrides: Partial<FieldEntry> = {}): FieldEntry {
    return {
        kind: 'field',
        key: name,
        type: 'text',
        name,
        theme: 'default',
        span: 6,
        highlighted: false,
        show: null,
        hasPreviousValue: false,
        previousValue: null,
        context: { helpText: null, translatable: false, highlighted: false },
        renderer: 'include',
        target: 'themes::default.input',
        element: 'input',
        chrome: 'none',
        field: { name, label: name, type: 'text' },
        extra: {},
        child: null,
        ...overrides,
    }
}

function block(fieldsOfBlock: BlockData['fields'], overrides: Partial<BlockData> = {}): BlockData {
    return { title: 'Block', description: null, theme: 'default', gridClasses: 'pt-4 gap-6', cols: '12', headerActions: [], fields: fieldsOfBlock, ...overrides }
}

describe('DetailBlock', () => {
    it('marks highlighted fields and shows the previous value only where one was recorded', () => {
        const wrapper = mountInScreen(
            DetailBlock,
            {
                block: block([
                    field('model.plain'),
                    field('model.proposed', { highlighted: true, span: 3 }),
                    field('model.changed', { highlighted: true, hasPreviousValue: true, previousValue: 'the old value' }),
                ]),
            },
            makeScreen({ model: {} }),
        )

        expect(wrapper.findAll('[data-highlight]')).toHaveLength(2)
        expect(wrapper.text()).toContain('was: the old value')
        expect(wrapper.html()).not.toContain('ring-amber')

        const [plain, proposed] = wrapper.findAll('.grid > div')
        expect(plain.classes()).toEqual(expect.arrayContaining(['col-span-1', 'sm:col-span-6']))
        expect(plain.classes().join(' ')).not.toContain('amber')
        expect(proposed.classes()).toEqual(expect.arrayContaining(['sm:col-span-3', '[&_select]:bg-amber-50']))
    })

    it('carries a data-theme marker on every non-default grid, nested blocks included', () => {
        const nested: BlockData['fields'][number] = { kind: 'block', key: 'b', span: 'full', show: null, block: block([], { title: 'Nested', theme: 'numbered' }) }
        const numbered = mountInScreen(DetailBlock, { block: block([nested], { theme: 'numbered' }) }, makeScreen())
        const plain = mountInScreen(DetailBlock, { block: block([field('model.title')]) }, makeScreen({ model: {} }))

        expect(numbered.findAll('[data-theme="numbered"]')).toHaveLength(2)
        expect(plain.find('[data-theme]').exists()).toBe(false)
    })

    it('renders the view\'s own blockActions slot once, in the head of the block, not in a nested block', () => {
        const nested: BlockData['fields'][number] = { kind: 'block', key: 'b', span: 'full', show: null, block: block([], { title: 'Nested' }) }
        const wrapper = mountInScreen(
            { render: () => h(DetailBlock, { block: block([nested], { title: 'Zz Header Actions Block' }) }, { blockActions: () => h('button', { type: 'button' }, 'ZZ-SLOT-BUTTON') }) },
            {},
            makeScreen(),
        )

        const html = wrapper.html()
        expect(html.split('ZZ-SLOT-BUTTON')).toHaveLength(2)
        expect(html.indexOf('Zz Header Actions Block')).toBeLessThan(html.indexOf('ZZ-SLOT-BUTTON'))
        expect(html.indexOf('ZZ-SLOT-BUTTON')).toBeLessThan(html.indexOf('Nested'))
    })
})
