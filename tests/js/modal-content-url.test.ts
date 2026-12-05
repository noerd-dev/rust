import { describe, expect, it } from 'vitest'
import { shallowMount } from '@vue/test-utils'
import ModalContent from '../../resources/js/components/ModalContent.vue'
import NoerdScreen from '../../resources/js/components/NoerdScreen.vue'

function modal(url: string | null): any {
    return {
        component: 'zz::detail', arguments: { modelId: 5 }, url, urlParameters: ['customerId'],
        position: 'center', size: 'default', forceFullscreen: false, source: null,
        key: 'm', iteration: 1, open: true, closing: false,
    }
}

describe('ModalContent', () => {
    // A routed modal shows the record's URL (`/customer/5?modal=true`): the
    // screen inside must not append its own parameters after it mounted.
    it('leaves the address bar to a modal that shows its route URL', () => {
        const wrapper = shallowMount(ModalContent, { props: { modal: modal('/zz/5?modal=true') } })

        expect(wrapper.findComponent(NoerdScreen).props('syncUrl')).toBe(false)
    })

    it('lets the screen of a modal without a route URL sync its parameters', () => {
        const wrapper = shallowMount(ModalContent, { props: { modal: modal(null) } })

        expect(wrapper.findComponent(NoerdScreen).props('syncUrl')).toBe(true)
    })
})
