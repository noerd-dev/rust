import { afterEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, h } from 'vue'
import { mount } from '@vue/test-utils'
import { modals, resetForTests, type ModalEntry } from '@noerd/modal-vue'
import ModalTitle from '../../resources/js/components/detail/ModalTitle.vue'
import { provideScreen } from '../../resources/js/composables/useScreen'
import type { ListHeaderAction, ListHeaderData } from '../../resources/js/components/list/types'
import { header, mountList, screenFor, tableList, withClasses } from './support/list-harness'

/*
 | The markup half of tests/Components/ListHeaderTest.php and
 | ListActionModalTargetTest.php: what the Vue list header draws from the
 | presented `list.header`.
 */

const modalHost = vi.hoisted(() => ({ modal: vi.fn(), modalRoute: vi.fn() }))
vi.mock('../../resources/js/runtime/modal-host', () => modalHost)

const newThing: ListHeaderAction = {
    index: 0,
    label: 'New Thing',
    heroicon: null,
    target: { kind: 'method', method: 'listAction', params: [null, []] },
    shortcut: { shortcut: 'n', badge: 'n' },
}
const exportSecondary: ListHeaderAction = {
    index: 1,
    label: 'Export',
    heroicon: null,
    target: { kind: 'method', method: 'exportSecondary', params: [null, []] },
    shortcut: null,
}

/** CollapsingHeaderListComponent: search, a picklist filter, CSV, a secondary and a primary action. */
function collapsingHeader(overrides: Partial<ListHeaderData> = {}): ListHeaderData {
    return header({
        csv: true,
        secondary: [exportSecondary],
        primary: [newThing],
        filters: [{ label: 'Color', column: 'color', kind: 'picklist', value: '', options: [{ value: 'red', label: 'Red' }], valueLabel: '', isCustomDate: false }],
        hasFilters: true,
        hasCollapsibleControls: true,
        hasControls: true,
        ...overrides,
    })
}

/** Every class attribute of the rendered markup (comments of the SFC templates left out). */
function classes(root: Element): string {
    return Array.from(root.querySelectorAll('[class]'))
        .map((element) => element.getAttribute('class'))
        .join(' ')
}

function press(key: string): void {
    window.dispatchEvent(new KeyboardEvent('keydown', { key, cancelable: true }))
}

function buttonsLabelled(root: Element, label: string): Element[] {
    return Array.from(root.querySelectorAll('button')).filter((button) => button.textContent?.trim().startsWith(label))
}

/** The filter row: the second row of the header. */
function filterRow(root: Element): Element | null {
    return Array.from(root.querySelectorAll('div')).find((element) => ['border-b', 'px-6', 'py-2', 'text-sm'].every((name) => element.classList.contains(name))) ?? null
}

afterEach(() => {
    document.body.innerHTML = ''
    resetForTests()
    modalHost.modal.mockReset()
    modalHost.modalRoute.mockReset()
})

/**
 * A list host's own header slot: x-noerd::modal-title next to a list whose
 * header the server presented.
 */
function mountCustomHeader(listHeader: ListHeaderData, props: Record<string, unknown> = {}) {
    const { screen, calls } = screenFor({ list: tableList({ header: listHeader }) })
    const Host = defineComponent({
        setup() {
            provideScreen(screen)

            return () => h(ModalTitle, props, { default: () => 'Custom Header' })
        },
    })

    return { wrapper: mount(Host, { attachTo: document.body }), calls }
}

describe('control injection into a custom header', () => {
    it('injects search and the YAML actions into a custom header of a list host', async () => {
        const { wrapper, calls } = mountCustomHeader(collapsingHeader({ csv: false, secondary: [], hasFilters: false, filters: [] }))

        expect(wrapper.text()).toContain('Custom Header')
        expect(wrapper.find('input[placeholder="Search"]').exists()).toBe(true)

        await wrapper.findAll('button').find((button) => button.text().startsWith('New Thing'))!.trigger('click')

        expect(calls).toContainEqual(['listAction', null, []])
    })

    it('suppresses the injection with listControls=false', () => {
        const { wrapper } = mountCustomHeader(collapsingHeader(), { listControls: false })

        expect(wrapper.text()).toContain('Custom Header')
        expect(wrapper.find('input[placeholder="Search"]').exists()).toBe(false)
        expect(wrapper.text()).not.toContain('New Thing')
    })

    it('keeps the search but hides the actions in picker mode', () => {
        const { wrapper } = mountCustomHeader(header({ hasCollapsibleControls: true, hasControls: true }))

        expect(wrapper.find('input[placeholder="Search"]').exists()).toBe(true)
        expect(wrapper.text()).not.toContain('New Thing')
    })

    it('wraps the injected controls in the listControlsShow gate', () => {
        const { wrapper } = mountCustomHeader(collapsingHeader(), { listControlsShow: false })
        const search = wrapper.find('input[placeholder="Search"]')

        // Rendered (keeps its state), only hidden — like x-show.
        expect(search.exists()).toBe(true)
        expect(search.isVisible()).toBe(false)
    })

    it('injects nothing when the list presents no controls', () => {
        const { wrapper } = mountCustomHeader(header({ search: null, hasControls: false, hasCollapsibleControls: false, hasFilterRow: false }))

        expect(wrapper.findAll('button')).toHaveLength(0)
        expect(wrapper.find('input').exists()).toBe(false)
    })
})

describe('header actions', () => {
    it('opens a modalRoute action as a route modal with the component as fallback', async () => {
        const action: ListHeaderAction = {
            index: 0,
            label: 'New Record',
            heroicon: null,
            target: { kind: 'route', route: 'zz.list.action.detail', component: 'zz::fallback-detail', arguments: [] },
            shortcut: null,
        }
        const { wrapper } = mountList(tableList({ header: header({ primary: [action] }) }))

        await wrapper.findAll('button').find((button) => button.text().startsWith('New Record'))!.trigger('click')

        expect(modalHost.modalRoute).toHaveBeenCalledWith('zz.list.action.detail', {}, expect.objectContaining({ fallbackComponent: 'zz::fallback-detail' }))
        expect(modalHost.modal).not.toHaveBeenCalled()
    })

    it('opens a modalComponent action as a component modal', async () => {
        const action: ListHeaderAction = {
            index: 1,
            label: 'Import Records',
            heroicon: 'arrow-up-tray',
            target: { kind: 'component', component: 'zz::import-modal', arguments: [] },
            shortcut: null,
        }
        const { wrapper } = mountList(tableList({ header: header({ primary: [action] }) }))

        await wrapper.findAll('button').find((button) => button.text().startsWith('Import Records'))!.trigger('click')

        expect(modalHost.modal).toHaveBeenCalledWith('zz::import-modal', {}, expect.anything())
        expect(modalHost.modalRoute).not.toHaveBeenCalled()
    })

    it('fires the presented shortcut of the first action', () => {
        const { calls } = mountList(tableList({ header: collapsingHeader({ primary: [{ ...newThing, shortcut: { shortcut: 'q', badge: 'q' } }] }) }))

        press('n')
        expect(calls).not.toContainEqual(['listAction', null, []])

        press('q')
        expect(calls).toContainEqual(['listAction', null, []])
    })

    it('guards every window shortcut of the header with the top-layer check', () => {
        const { wrapper, calls } = mountList(tableList({ header: collapsingHeader() }))

        // A list behind an open modal keeps its listener, but `n` in the modal must
        // not open the create dialog of the list below it, nor `s` focus its search.
        modals.push({ key: 'm1', component: 'x', arguments: {}, position: 'center', size: 'default', url: null, urlParameters: [], forceFullscreen: false, source: null, iteration: 1, open: true, closing: false } as ModalEntry)

        press('n')
        press('s')

        expect(calls).toEqual([])
        expect(document.activeElement).not.toBe(wrapper.find('input[placeholder="Search"]').element)
    })
})

describe('header rendering', () => {
    it('renders every control exactly once', () => {
        const { wrapper } = mountList(tableList({ header: collapsingHeader() }))

        expect(wrapper.findAll('input[placeholder="Search"]')).toHaveLength(1)
        expect(buttonsLabelled(wrapper.element, 'CSV')).toHaveLength(1)
        expect(buttonsLabelled(wrapper.element, 'Export')).toHaveLength(1)
        expect(buttonsLabelled(wrapper.element, 'New Thing')).toHaveLength(1)
    })

    it('keeps the title row on a single line instead of stacking below lg', () => {
        const { wrapper } = mountList(tableList({ header: collapsingHeader() }))

        expect(withClasses(wrapper, ['font-semibold', 'text-slate-900', 'flex', 'h-[30px]'])).not.toHaveLength(0)
        expect(withClasses(wrapper, ['font-semibold', 'text-slate-900', 'lg:flex', 'lg:h-[30px]'])).toHaveLength(0)
    })

    it('renders the filters on a second row that scrolls instead of wrapping or collapsing', () => {
        const { wrapper } = mountList(tableList({ header: collapsingHeader() }))
        const html = classes(wrapper.element)

        expect(filterRow(wrapper.element)).not.toBeNull()
        expect(html).not.toContain('drawer')
        expect(html).not.toContain('flex-wrap')
        expect(html).not.toContain('max-xl:')
        expect(html).not.toContain('xl:overflow-x-auto')
    })

    it('keeps room for focus rings inside the scrolling filter strip', () => {
        const { wrapper } = mountList(tableList({ header: collapsingHeader() }))
        const strips = withClasses(wrapper, ['overflow-x-scroll'])

        expect(strips).not.toHaveLength(0)
        for (const strip of strips) {
            for (const name of ['noerd-scrollbar', 'noerd-scrollbar-idle', '-mb-[6px]', 'p-1', 'min-w-0', 'flex-1']) {
                expect(strip.classList.contains(name)).toBe(true)
            }
        }
    })

    it('keeps the search field outside the scrolling strip and the filters inside it, all above the table', () => {
        const { wrapper } = mountList(tableList({ header: collapsingHeader() }))
        const search = wrapper.find('input[placeholder="Search"]').element
        const strip = withClasses(wrapper, ['overflow-x-scroll'])[0]
        const filter = wrapper.find('select').element
        const table = wrapper.find('table').element

        expect(strip.contains(search)).toBe(false)
        expect(strip.contains(filter)).toBe(true)

        const ordered = [search, strip, filter, table]
        for (let index = 1; index < ordered.length; index++) {
            expect(ordered[index - 1].compareDocumentPosition(ordered[index]) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
        }
    })

    it('puts CSV and the secondary actions on the title row next to the primary buttons', () => {
        const { wrapper } = mountList(tableList({ header: collapsingHeader() }))
        const row = filterRow(wrapper.element)!

        for (const label of ['CSV', 'Export', 'New Thing']) {
            const [button] = buttonsLabelled(wrapper.element, label)
            expect(row.contains(button)).toBe(false)
            expect(button.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
        }
    })

    it('renders no filter row when there is nothing to put in it', () => {
        const { wrapper } = mountList(tableList({ header: header({ search: null, hasFilterRow: false }) }))

        expect(filterRow(wrapper.element)).toBeNull()
        expect(classes(wrapper.element)).not.toContain('overflow-x-scroll')
    })

    it('opens the filter row for registry actions alone, without the scrolling strip', () => {
        const { wrapper } = mountList(tableList({ header: header({ search: null, hasFilterRow: true }) }))

        expect(filterRow(wrapper.element)).not.toBeNull()
        expect(classes(wrapper.element)).not.toContain('overflow-x-scroll')
    })
})
