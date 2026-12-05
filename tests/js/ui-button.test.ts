import { describe, expect, it } from 'vitest'
import { defineComponent, h } from 'vue'
import { flushPromises, mount } from '@vue/test-utils'
import Button from '../../resources/js/components/ui/Button.vue'
import { BUTTON_THEME_KEY } from '../../resources/js/components/ui/context'

/*
 | The button: theme-aware sizing and the icon-only variants. The heroicons load
 | lazily (one chunk per icon), so the icon's own classes are checked after the
 | async component resolved.
 */

/** The `buttonClasses` of the compact theme (resources/js/fields/themes/compact/theme.yml). */
const COMPACT_BUTTON_CLASSES = 'h-7 px-2.5 py-1 text-xs'

/** One element carries every given class — the Vue twin of assertElementHasClasses(). */
function elementWithClasses(html: string, classes: string[]): boolean {
    return [...html.matchAll(/class="([^"]*)"/g)].some((match) => {
        const present = match[1].trim().split(/\s+/)

        return classes.every((cls) => present.includes(cls))
    })
}

async function render(props: Record<string, unknown>, theme: string | null = null): Promise<string> {
    const Host = defineComponent({
        provide: { [BUTTON_THEME_KEY as symbol]: theme },
        render: () => h(Button, props),
    })
    const wrapper = mount(Host)
    await flushPromises()
    await new Promise((resolve) => setTimeout(resolve, 0))
    await flushPromises()

    return wrapper.html()
}

describe('theme-aware sizing', () => {
    it('renders the default size without a theme', async () => {
        expect(elementWithClasses(await render({}), ['h-8', 'px-4', 'py-1.5', 'text-sm'])).toBe(true)
    })

    it('follows the active theme when no explicit size is given', async () => {
        expect(elementWithClasses(await render({}, COMPACT_BUTTON_CLASSES), COMPACT_BUTTON_CLASSES.split(' '))).toBe(true)
    })

    it('lets an explicit size win over the theme', async () => {
        const html = await render({ size: 'lg' }, COMPACT_BUTTON_CLASSES)

        expect(elementWithClasses(html, ['h-10', 'px-5', 'py-2.5', 'text-base'])).toBe(true)
        expect(elementWithClasses(html, ['h-7'])).toBe(false)
    })

    it('accepts the theme classes as an explicit prop', async () => {
        expect(elementWithClasses(await render({ theme: COMPACT_BUTTON_CLASSES }), COMPACT_BUTTON_CLASSES.split(' '))).toBe(true)
    })

    it('lets a theme replace the default corner rounding, and keeps it otherwise', async () => {
        const numbered = await render({}, 'h-9 px-4 py-1.5 text-sm rounded-none')
        const compact = await render({}, COMPACT_BUTTON_CLASSES)

        expect(numbered).toContain('rounded-none')
        expect(numbered).not.toContain('rounded-sm')
        expect(compact).toContain('rounded-sm')
    })

    it('keeps icon-only variants at their fixed square size under a theme', async () => {
        const html = await render({ variant: 'control', icon: 'view-columns', type: 'button' }, COMPACT_BUTTON_CLASSES)

        expect(elementWithClasses(html, ['h-8', 'w-8'])).toBe(true)
        expect(elementWithClasses(html, ['h-7'])).toBe(false)
    })
})

describe('control variant', () => {
    it('renders a bordered square icon button', async () => {
        const html = await render({ variant: 'control', icon: 'view-columns', type: 'button' })

        expect(elementWithClasses(html, ['border', 'border-gray-300', 'h-8', 'w-8'])).toBe(true)
        expect(elementWithClasses(html, ['w-4', 'h-4'])).toBe(true)
    })

    it('leaves the borderless icon variant untouched', async () => {
        const html = await render({ variant: 'icon', icon: 'view-columns', type: 'button' })

        expect(elementWithClasses(html, ['h-8', 'w-8'])).toBe(true)
        expect(elementWithClasses(html, ['w-5', 'h-5'])).toBe(true)
        expect(elementWithClasses(html, ['border', 'border-gray-300'])).toBe(false)
    })
})
