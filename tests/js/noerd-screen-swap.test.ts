import { describe, expect, it } from 'vitest'
import { defineComponent, h, nextTick } from 'vue'
import { mount } from '@vue/test-utils'
import NoerdScreen from '../../resources/js/components/NoerdScreen.vue'
import { useScreen } from '../../resources/js/composables/useScreen'
import { views } from '../../resources/js/runtime/registry'
import type { ScreenPayload } from '../../resources/js/runtime/screen'

function payload(id: string, label: string): ScreenPayload {
    return {
        id, name: 'zz-swap', view: 'zz-swap', layout: 'app', title: null, state: {}, path: '/zz',
        props: { label }, errors: {}, events: [], listeners: [], url: {},
    }
}

describe('NoerdScreen', () => {
    // After an Inertia visit a shell screen (sidebar, top bar) arrives as a new
    // instance: its view must read the new instance, not the one it was first given.
    it('hands the view the new instance when the payload is a new screen', async () => {
        views.register('zz-swap', defineComponent({
            setup() {
                const screen = useScreen()

                return () => h('span', String(screen.props.value.label))
            },
        }))

        const wrapper = mount(NoerdScreen, { props: { payload: payload('a', 'before') } })
        expect(wrapper.text()).toBe('before')

        await wrapper.setProps({ payload: payload('b', 'after') })
        await nextTick()

        expect(wrapper.text()).toBe('after')
    })

    // A page re-renders its embedded detail on every live sync: a payload of
    // the same screen with the same arguments must not overwrite what the
    // person typed into the living one.
    it('keeps the state of the living screen when the parent mounts it again with the same arguments', async () => {
        views.register('zz-swap', defineComponent({
            setup() {
                const screen = useScreen()

                return () => h('span', String(screen.state.typed ?? ''))
            },
        }))

        // Every render of the parent gives the child another id (it follows the
        // request URL); the mount key stays the same for the same arguments.
        const first = { ...payload('a', 'x'), mount: 'm1', state: { typed: '' } }
        const wrapper = mount(NoerdScreen, { props: { payload: first } })
        const screen = (wrapper.vm as unknown as { instance: { state: Record<string, unknown> } }).instance
        screen.state.typed = 'mine'
        await nextTick()

        await wrapper.setProps({ payload: { ...payload('b', 'x'), mount: 'm1', state: { typed: '' } } })
        await nextTick()

        expect(wrapper.text()).toBe('mine')
    })

    it('replaces the state when the parent mounts the screen with other arguments', async () => {
        views.register('zz-swap', defineComponent({
            setup() {
                const screen = useScreen()

                return () => h('span', String(screen.state.typed ?? ''))
            },
        }))

        const wrapper = mount(NoerdScreen, { props: { payload: { ...payload('a', 'x'), mount: 'm1', state: { typed: '' } } } })
        const screen = (wrapper.vm as unknown as { instance: { state: Record<string, unknown> } }).instance
        screen.state.typed = 'mine'
        await nextTick()

        await wrapper.setProps({ payload: { ...payload('b', 'x'), mount: 'm2', state: { typed: 'stored' } } })
        await nextTick()

        expect(wrapper.text()).toBe('stored')
    })
})
