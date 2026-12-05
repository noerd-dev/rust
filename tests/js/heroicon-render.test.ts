import { describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import Icon from '../../resources/js/components/ui/Icon.vue'

describe('Icon', () => {
    // The lazily globbed icon chunk must render an <svg>: the package's
    // top-level CommonJS files arrived without a default export and the
    // icon rendered an empty placeholder.
    it.each(['outline', 'solid', 'mini', 'micro'])('renders a %s heroicon by its name', async (variant) => {
        const wrapper = mount(Icon, { props: { name: 'clock', variant } })

        // The first import of a chunk may take longer than one tick.
        await vi.waitFor(async () => {
            await flushPromises()
            expect(wrapper.find('svg').exists()).toBe(true)
        })
    })
})
