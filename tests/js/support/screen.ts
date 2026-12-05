import { defineComponent, h, type Component } from 'vue'
import { mount } from '@vue/test-utils'
import { ScreenInstance, type ScreenPayload } from '../../../resources/js/runtime/screen'
import { SCREEN_KEY } from '../../../resources/js/composables/useScreen'

/**
 * A screen instance as the runtime builds it from a server payload, without
 * a server: the component tests mount Vue components against it.
 */
export function makeScreen(state: Record<string, any> = {}, props: Record<string, any> = {}, extra: Partial<ScreenPayload> = {}): ScreenInstance {
    return new ScreenInstance({
        id: 'test-screen',
        name: 'noerd-test::screen',
        view: 'noerd::test',
        layout: 'none',
        title: null,
        state,
        path: '/zz-test',
        props,
        errors: {},
        events: [],
        listeners: [],
        url: {},
        ...extra,
    })
}

/**
 * Mount `component` with `props` inside the given screen (what useScreen() injects).
 */
export function mountInScreen(component: Component, props: Record<string, any>, screen: ScreenInstance = makeScreen(), options: Record<string, any> = {}) {
    const Host = defineComponent({
        setup() {
            return () => h(component as any, props)
        },
    })

    return mount(Host, {
        ...options,
        global: { ...(options.global ?? {}), provide: { [SCREEN_KEY as symbol]: screen, ...(options.global?.provide ?? {}) } },
    })
}
