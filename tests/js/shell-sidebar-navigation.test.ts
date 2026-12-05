import { describe, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import SidebarNavigation from '../../resources/js/views/layout/sidebar-navigation.vue'
import { makeScreen, mountInScreen } from './support/screen'

/*
 | Ported from tests/Feature/NavigationSubmenuTest.php ("renders a
 | sub-navigation as one entry and its own panel with a back link"): which
 | block is a sub-navigation and which entries it holds is resolved on the
 | server (SidebarNavigation::$blocks, asserted there); the entry, the panel
 | and the back link are drawn here.
 */

function entry(title: string, key: string) {
    return {
        title,
        heroicon: null,
        external: false,
        hasTarget: true,
        isActive: false,
        href: `/${key}`,
        isLink: false,
        modalRoute: null,
        modalComponent: null,
        arguments: {},
        newRoute: null,
        newComponent: null,
        newArguments: {},
        newSize: null,
        key,
    }
}

const blocks = [
    { key: 0, title: 'Zz Stock', rawTitle: 'Zz Stock', heroicon: null, style: 'list', isSubmenu: false, entries: [entry('Zz Items', 'zz.sub.items')], entry: null },
    {
        key: 1,
        title: 'Zz Settings',
        rawTitle: 'Zz Settings',
        heroicon: 'cog-6-tooth',
        style: 'list',
        isSubmenu: true,
        entries: [entry('Zz General', 'zz.sub.general'), entry('Zz Printers', 'zz-sub/printers')],
        entry: null,
    },
]

function mountSidebar() {
    const screen = makeScreen({ expanded: [false], openSubmenu: null, blocks }, {})
    screen.call = vi.fn(() => Promise.resolve(null)) as typeof screen.call
    screen.set = vi.fn() as typeof screen.set
    const wrapper = mountInScreen(SidebarNavigation, {}, screen, { attachTo: document.body })

    return { wrapper, screen }
}

function isShown(element: Element): boolean {
    return (element as HTMLElement).style.display !== 'none'
}

describe('sidebar sub-navigation', () => {
    it('renders a sub-navigation as one entry that opens its own panel with a back link', async () => {
        const { wrapper } = mountSidebar()

        const trigger = wrapper.findAll('button').find((button) => button.text().includes('Zz Settings'))!
        expect(trigger.attributes('aria-expanded')).toBe('false')

        const back = wrapper.findAll('button').find((button) => button.text().includes('Back'))!
        const panel = back.element.parentElement!
        expect(panel.textContent).toContain('Zz General')
        expect(panel.textContent).toContain('Zz Printers')
        expect(isShown(panel)).toBe(false)

        await trigger.trigger('click')
        await nextTick()
        expect(trigger.attributes('aria-expanded')).toBe('true')
        expect(isShown(panel)).toBe(true)

        await back.trigger('click')
        await nextTick()
        expect(trigger.attributes('aria-expanded')).toBe('false')
    })

    it('keeps the collapsible heading of a normal block, persisted through openStatus', async () => {
        const { wrapper, screen } = mountSidebar()

        const heading = wrapper.findAll('button').find((button) => button.text().includes('Zz Stock'))!
        await heading.trigger('click')

        expect(screen.call).toHaveBeenCalledWith('openStatus', 'Zz Stock')
        expect(screen.set).toHaveBeenCalledWith('expanded.0', true)
    })
})
