import { afterEach, describe, expect, it, vi } from 'vitest'
import { computed, defineComponent, h, provide, ref } from 'vue'
import { mount } from '@vue/test-utils'
import { MODAL_CONTEXT, modals, resetForTests, type ModalContext, type ModalEntry } from '@noerd/modal-vue'
import {
    activeListId,
    clampRow,
    isEditableElement,
    isTopLayer,
    matchesShortcut,
    parseShortcut,
    useListKeyboard,
    useShortcut,
} from '../../resources/js/composables/useKeyboard'

const key = (k: string, mods: Partial<KeyboardEvent> = {}) => ({ key: k, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, repeat: false, ...mods })

function press(k: string, mods: KeyboardEventInit = {}): KeyboardEvent {
    const event = new KeyboardEvent('keydown', { key: k, cancelable: true, ...mods })
    window.dispatchEvent(event)

    return event
}

function openModal(key: string): void {
    modals.push({ key, component: 'x', arguments: {}, position: 'center', size: 'default', url: null, urlParameters: [], forceFullscreen: false, source: null, iteration: 1, open: true, closing: false } as ModalEntry)
}

function modalContext(modalKey: string): ModalContext {
    return { isModal: true, isRight: false, modalControlsClass: '', modalTitleId: `t-${modalKey}`, modalFullscreen: computed(() => false), modalKey }
}

/**
 * Mount `setup` inside an optional modal context, like a list rendered in a modal panel.
 */
function mountWith<T>(setup: () => T, modalKey: string | null = null): { wrapper: ReturnType<typeof mount>; result: T } {
    let result!: T
    const Inner = defineComponent({
        setup() {
            result = setup()

            return () => h('div')
        },
    })
    const Outer = defineComponent({
        setup() {
            if (modalKey) {
                provide(MODAL_CONTEXT, modalContext(modalKey))
            }

            return () => h(Inner)
        },
    })

    return { wrapper: mount(Outer, { attachTo: document.body }), result }
}

afterEach(() => {
    resetForTests()
    modals.splice(0)
    activeListId.value = null
    document.body.innerHTML = ''
})

describe('shortcut rules', () => {
    it('matches shortcuts like keyboard.js', () => {
        const save = parseShortcut('ctrl+enter')
        const n = parseShortcut('n')

        expect(save).toEqual({ key: 'enter', ctrl: true, shift: false, alt: false, meta: false })
        expect(matchesShortcut(key('Enter', { ctrlKey: true }), save)).toBe(true)
        expect(matchesShortcut(key('Enter', { metaKey: true }), save)).toBe(true)
        expect(matchesShortcut(key('Enter'), save)).toBe(false)
        expect(matchesShortcut(key('Enter', { ctrlKey: true, repeat: true }), save)).toBe(false)
        expect(matchesShortcut({ ctrlKey: true }, save)).toBe(false)

        expect(matchesShortcut(key('n'), n)).toBe(true)
        expect(matchesShortcut(key('N', { shiftKey: true }), n)).toBe(true)
        expect(matchesShortcut(key('n', { ctrlKey: true }), n)).toBe(false)
        expect(matchesShortcut(key('n', { altKey: true }), n)).toBe(false)
    })

    it('recognises editable elements', () => {
        const input = document.createElement('input')
        const div = document.createElement('div')
        const editable = document.createElement('div')
        editable.setAttribute('contenteditable', 'true')
        const child = document.createElement('span')
        editable.appendChild(child)

        expect(isEditableElement(input)).toBe(true)
        expect(isEditableElement(div)).toBe(false)
        expect(isEditableElement(child)).toBe(true)
        expect(isEditableElement(null)).toBe(false)
    })

    it('keeps the highlighted row inside the page', () => {
        expect(clampRow(0, -1, 3)).toBe(0)
        expect(clampRow(0, 1, 3)).toBe(1)
        expect(clampRow(2, 1, 3)).toBe(2)
        expect(clampRow('1', 1, 3)).toBe(2)
        expect(clampRow(5, 1, 0)).toBe(0)
    })
})

describe('top layer', () => {
    it('is the page while no modal is open, then only the topmost modal', () => {
        expect(isTopLayer(null)).toBe(true)

        openModal('a')
        expect(isTopLayer(null)).toBe(false)
        expect(isTopLayer({ modalKey: 'a' })).toBe(true)

        openModal('b')
        expect(isTopLayer({ modalKey: 'a' })).toBe(false)
        expect(isTopLayer({ modalKey: 'b' })).toBe(true)
    })
})

describe('useShortcut', () => {
    it('fires the search-focus shortcut on the top layer only and never while typing', () => {
        const handler = vi.fn()
        mountWith(() => useShortcut('s', handler))

        expect(press('s').defaultPrevented).toBe(true)
        expect(handler).toHaveBeenCalledTimes(1)

        press('s', { ctrlKey: true })
        expect(handler).toHaveBeenCalledTimes(1)

        const input = document.createElement('input')
        document.body.appendChild(input)
        input.focus()
        press('s')
        expect(handler).toHaveBeenCalledTimes(1)
        input.blur()

        // A list behind an open modal stays quiet.
        openModal('m')
        press('s')
        expect(handler).toHaveBeenCalledTimes(1)
    })

    it('fires the new-entry shortcut of a list inside the top modal', () => {
        const pageHandler = vi.fn()
        const modalHandler = vi.fn()
        mountWith(() => useShortcut('n', pageHandler))
        mountWith(() => useShortcut(ref('n'), modalHandler), 'm1')
        openModal('m1')

        press('n')

        expect(pageHandler).not.toHaveBeenCalled()
        expect(modalHandler).toHaveBeenCalledTimes(1)
    })

    it('stops listening when unmounted or disabled', () => {
        const handler = vi.fn()
        const enabled = ref(false)
        const { wrapper } = mountWith(() => useShortcut('n', handler, { enabled }))

        press('n')
        expect(handler).not.toHaveBeenCalled()

        enabled.value = true
        press('n')
        expect(handler).toHaveBeenCalledTimes(1)

        wrapper.unmount()
        press('n')
        expect(handler).toHaveBeenCalledTimes(1)
    })
})

describe('useListKeyboard', () => {
    it('moves the highlighted row with the arrows and opens it with Enter', () => {
        const onEnter = vi.fn()
        const { result } = mountWith(() => useListKeyboard({ listId: 'list-a', rowCount: () => 3, onEnter }))

        expect(activeListId.value).toBe('list-a')

        press('ArrowDown')
        press('ArrowDown')
        press('ArrowDown')
        expect(result.selectedRow.value).toBe(2)

        press('ArrowUp')
        expect(result.selectedRow.value).toBe(1)

        const enter = press('Enter')
        expect(enter.defaultPrevented).toBe(true)
        expect(onEnter).toHaveBeenCalledWith(1)
    })

    it('leaves the keys to the list that claimed them last', () => {
        const first = vi.fn()
        const second = vi.fn()
        const a = mountWith(() => useListKeyboard({ listId: 'a', rowCount: () => 2, onEnter: first }))
        mountWith(() => useListKeyboard({ listId: 'b', rowCount: () => 2, onEnter: second }))

        press('Enter')
        expect(second).toHaveBeenCalledTimes(1)
        expect(first).not.toHaveBeenCalled()

        a.result.claim()
        press('ArrowDown')
        press('Enter')
        expect(first).toHaveBeenCalledWith(1)
        expect(second).toHaveBeenCalledTimes(1)
    })

    it('stays quiet behind a modal, in a field and without rows', () => {
        const onEnter = vi.fn()
        const rows = ref(0)
        mountWith(() => useListKeyboard({ listId: 'page-list', rowCount: rows, onEnter }))

        press('Enter')
        expect(onEnter).not.toHaveBeenCalled()

        rows.value = 2
        const input = document.createElement('input')
        document.body.appendChild(input)
        input.focus()
        expect(press('ArrowDown').defaultPrevented).toBe(false)
        input.blur()

        openModal('m')
        press('Enter')
        expect(onEnter).not.toHaveBeenCalled()
    })
})
