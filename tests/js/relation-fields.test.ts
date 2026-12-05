import { beforeAll, describe, expect, it, vi } from 'vitest'

const opened: Array<{ kind: string; target: string; args: unknown; options: unknown }> = []

vi.mock('../../resources/js/runtime/modal-host', () => ({
    modal: (target: string, args: unknown, options: unknown) => opened.push({ kind: 'modal', target, args, options }),
    modalRoute: (target: string, args: unknown, options: unknown) => opened.push({ kind: 'modalRoute', target, args, options }),
}))

import RelationBox from '../../resources/js/views/relation-box.vue'
import RelationFieldView from '../../resources/js/views/noerd-relation-field.vue'
import DefaultRelationField from '../../resources/js/fields/themes/default/relation-field.vue'
import CompactRelationField from '../../resources/js/fields/themes/compact/relation-field.vue'
import NumberedRelationField from '../../resources/js/fields/themes/numbered/relation-field.vue'
import { fields } from '../../resources/js/runtime/registry'
import { makeScreen, mountInScreen } from './support/screen'

/**
 * The relation box tiles (RelationBoxTest) and the relation field theme
 * templates (RelationFieldThemeTest) — the markup the Blade tests asserted.
 */
beforeAll(() => {
    fields.register('noerd::themes.default.relation-field', DefaultRelationField)
    fields.register('noerd::themes.compact.relation-field', CompactRelationField)
    fields.register('noerd::themes.numbered.relation-field', NumberedRelationField)
})

describe('relation box', () => {
    it('opens a route tile without rewriting the url and a component tile as a modal', async () => {
        const screen = makeScreen({
            resolvedRelations: [
                { label: 'Tenant Apps', heroicon: 'users', modalRoute: 'zz.relation.tiles', modalComponent: null, arguments: { tenantId: 1 }, count: 3 },
                { label: 'Yaml Tile', heroicon: 'users', modalRoute: null, modalComponent: 'zz::tenant-apps-list', arguments: [], count: 0 },
            ],
        })
        const wrapper = mountInScreen(RelationBox, {}, screen)
        const buttons = wrapper.findAll('button')

        expect(buttons.map((button) => button.text())).toEqual(['Tenant Apps (3)', 'Yaml Tile (0)'])

        await buttons[0].trigger('click')
        await buttons[1].trigger('click')

        expect(opened[0]).toMatchObject({ kind: 'modalRoute', target: 'zz.relation.tiles', args: { tenantId: 1 }, options: { rewriteUrl: false } })
        expect(opened[1]).toMatchObject({ kind: 'modal', target: 'zz::tenant-apps-list', args: {} })
    })
})

describe('relation field templates', () => {
    const state = { fieldName: 'detailData.theme_test_id', label: 'Theme Test', value: null, displayTitle: '', required: false, readonly: false, helpText: '', theme: 'default', listComponent: 'theme-tests-list' }
    const props = (template: string, number: number | null = null) => ({
        template,
        selectionContext: 'detailData.theme_test_id',
        numberedRowField: { name: 'detailData.theme_test_id', label: 'Theme Test', required: false, number, helpText: '' },
    })

    it('renders the default template with the label above the control', () => {
        const wrapper = mountInScreen(RelationFieldView, {}, makeScreen(state, props('themes::default.relation-field')))

        expect(wrapper.find('label').classes()).not.toContain('w-36')
        expect(wrapper.find('.tabular-nums').exists()).toBe(false)
    })

    it('renders the compact template with the label to the left', () => {
        const wrapper = mountInScreen(RelationFieldView, {}, makeScreen(state, props('themes::compact.relation-field')))

        expect(wrapper.find('label').classes()).toEqual(expect.arrayContaining(['w-36', 'shrink-0', 'truncate']))
        expect(wrapper.find('input').classes()).toContain('h-7')
    })

    it('renders the numbered template inside the numbered row chrome', () => {
        const wrapper = mountInScreen(RelationFieldView, {}, makeScreen(state, props('themes::numbered.relation-field', 7)))

        expect(wrapper.html()).toContain('bg-zinc-100')
        expect(wrapper.find('.tabular-nums').text()).toBe('7')
        expect(wrapper.find('input').classes()).toContain('rounded-none')
    })
})
