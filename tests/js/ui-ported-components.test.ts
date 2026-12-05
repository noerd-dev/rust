import { describe, expect, it } from 'vitest'
import { defineComponent, h, nextTick } from 'vue'
import { flushPromises, mount } from '@vue/test-utils'
import { MODAL_CONTEXT } from '@noerd/modal-vue'
import ActionMenu from '../../resources/js/components/ui/ActionMenu.vue'
import ActionMenuItem from '../../resources/js/components/ui/ActionMenuItem.vue'
import Toggle from '../../resources/js/components/ui/Toggle.vue'
import ToggleGroup from '../../resources/js/components/ui/ToggleGroup.vue'
import ModalTitle from '../../resources/js/components/detail/ModalTitle.vue'
import TiptapEditor from '../../resources/js/components/detail/fields/TiptapEditor.vue'
import { makeScreen, mountInScreen } from './support/screen'

/*
 | Ported from the PHP tests of the former Blade components (ToggleTest,
 | ActionMenuTest, ModalTitleActionsSlotTest, RichTextTest): the same
 | behaviour, proven on the Vue components that replaced them.
 */

describe('Toggle', () => {
    it('renders a switch bound like a checkbox with its label and hint', async () => {
        const wrapper = mount(Toggle, { props: { modelValue: false, label: 'Zz label', description: 'Zz hint', id: 'zz-toggle' } })
        const input = wrapper.find('input')

        expect(input.attributes('type')).toBe('checkbox')
        expect(input.attributes('role')).toBe('switch')
        expect(input.attributes('disabled')).toBeUndefined()
        expect(wrapper.find('label').attributes('for')).toBe('zz-toggle')
        expect(wrapper.text()).toContain('Zz label')
        expect(wrapper.text()).toContain('Zz hint')

        await input.setValue(true)
        expect(wrapper.emitted('update:modelValue')?.at(-1)).toEqual([true])
    })

    it('disables the switch', () => {
        const wrapper = mount(Toggle, { props: { modelValue: false, label: 'Zz', disabled: true } })

        expect(wrapper.find('input').attributes('disabled')).toBeDefined()
        expect(wrapper.find('label').classes()).toContain('cursor-not-allowed')
    })

    it('renders the switches of a toggle group as padded rows of one card', () => {
        const grouped = mount(ToggleGroup, {
            props: { title: 'Zz group' },
            slots: {
                default: () => [
                    h(Toggle, { modelValue: false, label: 'Zz A' }),
                    h(Toggle, { modelValue: false, label: 'Zz B' }, { below: () => h('span', 'zz-below') }),
                ],
            },
        })
        const standalone = mount(Toggle, { props: { modelValue: false, label: 'Zz' } })

        expect(grouped.text()).toContain('Zz group')
        expect(grouped.text()).toContain('zz-below')
        expect(grouped.html()).toContain('divide-y')
        expect(grouped.html()).toContain('*:px-4 *:py-4')
        expect(grouped.findAll('[role="switch"]')).toHaveLength(2)
        expect(standalone.html()).not.toContain('*:px-4')
    })
})

describe('ActionMenu', () => {
    const menu = (props: Record<string, unknown> = {}, slots: Record<string, any> = {}) =>
        mount(ActionMenu, {
            attachTo: document.body,
            props,
            slots: { default: () => [h(ActionMenuItem, null, () => 'First'), h(ActionMenuItem, { href: '/zz', active: true }, () => 'Second')], ...slots },
        })

    it('renders a kebab trigger and a role menu panel by default', () => {
        const wrapper = menu()

        expect(wrapper.find('button[aria-haspopup="true"]').exists()).toBe(true)
        expect(wrapper.find('[role="menu"]').exists()).toBe(true)
        wrapper.unmount()
    })

    it('replaces the default trigger with the trigger slot', () => {
        const wrapper = menu({}, { trigger: () => h('button', { class: 'zz-trigger' }, 'My Trigger') })

        expect(wrapper.text()).toContain('My Trigger')
        expect(wrapper.find('button[aria-haspopup="true"]').exists()).toBe(false)
        wrapper.unmount()
    })

    it('aligns the panel to the left when asked', () => {
        const left = menu({ align: 'left' })
        const right = menu()

        expect(left.find('[role="menu"]').classes()).toEqual(expect.arrayContaining(['left-0', 'origin-top-left']))
        expect(right.find('[role="menu"]').classes()).toEqual(expect.arrayContaining(['right-0', 'origin-top-right']))
        left.unmount()
        right.unmount()
    })

    it('anchors the panel instead of positioning it absolutely', () => {
        const wrapper = menu({ anchor: true })

        expect(wrapper.find('[role="menu"]').classes()).not.toContain('absolute')
        wrapper.unmount()
    })

    it('renders an item as a link only when a href is given, marks the active one and keeps every entry keyboard-reachable', () => {
        const wrapper = menu()
        const [first, second] = wrapper.findAll('[role="menuitem"]')

        expect(first.element.tagName).toBe('BUTTON')
        expect(second.element.tagName).toBe('A')
        expect(second.attributes('href')).toBe('/zz')
        expect(second.classes()).toEqual(expect.arrayContaining(['font-semibold', 'text-gray-900']))
        expect(first.classes()).not.toContain('font-semibold')
        expect(first.attributes('tabindex')).toBe('-1')
        expect(second.attributes('tabindex')).toBe('-1')
        wrapper.unmount()
    })

    it('closes the menu when an item is clicked', async () => {
        const wrapper = menu()
        await wrapper.find('button[aria-haspopup="true"]').trigger('click')
        expect((wrapper.vm as any).open).toBe(true)

        await wrapper.find('[role="menuitem"]').trigger('click')
        expect((wrapper.vm as any).open).toBe(false)
        wrapper.unmount()
    })

    it('stops Escape only while the menu is open, so a closed menu leaves it to the modal', async () => {
        const wrapper = menu()
        const root = wrapper.find('[data-noerd-action-menu]')

        const closedEscape = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
        root.element.dispatchEvent(closedEscape)
        expect(closedEscape.defaultPrevented).toBe(false)

        await wrapper.find('button[aria-haspopup="true"]').trigger('click')
        await nextTick()
        const openEscape = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
        root.element.dispatchEvent(openEscape)
        expect(openEscape.defaultPrevented).toBe(true)
        expect((wrapper.vm as any).open).toBe(false)
        wrapper.unmount()
    })
})

describe('ModalTitle', () => {
    const inModal = (slots: Record<string, any>) =>
        mount(
            defineComponent({
                provide: {
                    [MODAL_CONTEXT as symbol]: { isModal: true, isRight: false, modalControlsClass: 'zz-controls', modalTitleId: 'zz-title-id', modalFullscreen: { value: false } },
                },
                render: () => h(ModalTitle, null, slots),
            }),
        )

    it('renders the actions slot with modal-aware spacing in the header', () => {
        const wrapper = inModal({ default: () => 'My Title', actions: () => h('button', 'Zz action') })

        expect(wrapper.text()).toContain('My Title')
        expect(wrapper.text()).toContain('Zz action')
        expect(wrapper.find('.zz-controls').exists()).toBe(true)
    })

    it('omits the actions wrapper when no actions slot is passed', () => {
        const wrapper = inModal({ default: () => 'Just A Title' })

        expect(wrapper.text()).toContain('Just A Title')
        expect(wrapper.find('.ml-auto').exists()).toBe(false)
    })

    it('binds the title text to the id the modal panel labels its dialog with', () => {
        const wrapper = inModal({ default: () => 'Named' })

        expect(wrapper.find('#zz-title-id').text()).toBe('Named')
    })
})

describe('Rich text editor', () => {
    it('exposes the toggle state of its toolbar buttons', async () => {
        const wrapper = mountInScreen(TiptapEditor, { field: 'detailData.body' }, makeScreen({ detailData: { body: '<p>Zz</p>' } }))
        await flushPromises()

        const pressed = wrapper.findAll('button[aria-pressed]')
        expect(pressed.length).toBeGreaterThan(0)
        expect(pressed.every((button) => ['true', 'false'].includes(String(button.attributes('aria-pressed'))))).toBe(true)
    })

    it('turns the frame red when the bound field carries a validation error', async () => {
        const failing = mountInScreen(TiptapEditor, { field: 'detailData.body', hasError: true }, makeScreen({ detailData: { body: '' } }))
        const valid = mountInScreen(TiptapEditor, { field: 'detailData.body', hasError: false }, makeScreen({ detailData: { body: '' } }))
        await flushPromises()

        expect(failing.html()).toContain('border-red-500')
        expect(valid.html()).not.toContain('border-red-500')
    })
})
