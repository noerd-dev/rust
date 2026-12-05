import { onBeforeUnmount, onMounted, ref, unref, type Ref } from 'vue'
import { modals, topModal, useModalContext, type ModalContext } from '@noerd/modal-vue'

/**
 * Keyboard rules shared by the page shortcuts (save, delete), the list header
 * shortcuts (search focus, new entry) and the list row navigation, with
 * window listeners that only fire on the layer the reader is looking at.
 */

export interface ParsedShortcut {
    key: string
    ctrl: boolean
    shift: boolean
    alt: boolean
    meta: boolean
}

/**
 * `"ctrl+enter"`, `"n"` → the key and its modifiers.
 */
export function parseShortcut(shortcut: string): ParsedShortcut {
    const parts = String(shortcut)
        .toLowerCase()
        .split('+')
        .map((part) => part.trim())
    const key = parts.pop() ?? ''

    return {
        key,
        ctrl: parts.includes('ctrl'),
        shift: parts.includes('shift'),
        alt: parts.includes('alt'),
        meta: parts.includes('meta'),
    }
}

export type ShortcutEvent = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey' | 'repeat'>

/**
 * Does a keydown event trigger the parsed shortcut?
 *
 * `ctrl` accepts Cmd on macOS as well. A shortcut WITHOUT ctrl/meta/alt never
 * fires while one of them is held — "n" must not open a record when the reader
 * presses Ctrl+N or types an AltGr character. Shift is only checked when the
 * shortcut asks for it: on many layouts "/" or "?" need Shift to be typed.
 * A held key (auto-repeat) never triggers: one press, one action.
 */
export function matchesShortcut(event: Partial<ShortcutEvent>, parsed: ParsedShortcut): boolean {
    if (event.repeat) {
        return false
    }
    if ((event.key ?? '').toLowerCase() !== parsed.key) {
        return false
    }

    const ctrlOrMeta = Boolean(event.ctrlKey || event.metaKey)

    if (parsed.ctrl && !ctrlOrMeta) {
        return false
    }
    if (parsed.meta && !event.metaKey) {
        return false
    }
    if (!parsed.ctrl && !parsed.meta && ctrlOrMeta) {
        return false
    }
    if (parsed.alt !== Boolean(event.altKey)) {
        return false
    }
    if (parsed.shift && !event.shiftKey) {
        return false
    }

    return true
}

/**
 * Is the element a place the reader types into? Keys pressed there belong to
 * the field (Backspace deletes a character, arrows move the caret), never to a
 * page or list shortcut.
 */
export function isEditableElement(el: Element | null | undefined): boolean {
    if (!el) {
        return false
    }

    return (
        ['INPUT', 'TEXTAREA', 'SELECT'].includes(el.tagName) ||
        Boolean((el as HTMLElement).isContentEditable) ||
        Boolean(el.closest?.('[contenteditable]:not([contenteditable="false"])'))
    )
}

/**
 * The highlighted row after an arrow key: one step in `direction`, kept inside
 * the rows of the current page (0 .. rowCount - 1).
 */
export function clampRow(current: number | string, direction: number, rowCount: number): number {
    const count = Math.max(0, Math.trunc(Number(rowCount) || 0))

    if (count === 0) {
        return 0
    }

    const next = (Math.trunc(Number(current)) || 0) + direction

    return Math.min(count - 1, Math.max(0, next))
}

/**
 * Whether content in the modal `context` (null = the page under all modals)
 * is on the layer the reader is looking at: the page while no modal is open,
 * otherwise only the topmost modal. Every page, detail and list behind an open
 * modal stays mounted and keeps its window listeners — without this one
 * ctrl+enter saved the record under the modal as well.
 */
export function isTopLayer(context: Pick<ModalContext, 'modalKey'> | null): boolean {
    const top = topModal()

    if (!top || modals.length === 0) {
        return context === null
    }

    return context !== null && top.key === context.modalKey
}

/**
 * isTopLayer() bound to the modal the calling component renders in.
 */
export function useTopLayer(): () => boolean {
    const context = useModalContext()

    return () => isTopLayer(context)
}

export interface ShortcutOptions {
    /** Fire only while the reader does not type into a field (default: when the shortcut has no modifier). */
    ignoreEditable?: boolean
    /** Switch the shortcut off (a hidden button keeps no live shortcut). */
    enabled?: Ref<boolean> | boolean
}

/**
 * A window keydown shortcut that fires on the top layer only. A shortcut
 * without ctrl/meta/alt never fires while the reader types into a field —
 * the shortcut strings KeyboardShortcutHelper hands to the client.
 */
export function useShortcut(shortcut: Ref<string | null | undefined> | string | null | undefined, handler: (event: KeyboardEvent) => void, options: ShortcutOptions = {}): void {
    const topLayer = useTopLayer()

    const listener = (event: KeyboardEvent): void => {
        const value = unref(shortcut)
        if (!value || unref(options.enabled ?? true) === false) {
            return
        }

        const parsed = parseShortcut(value)
        if (!matchesShortcut(event, parsed) || !topLayer()) {
            return
        }

        const plain = !parsed.ctrl && !parsed.meta && !parsed.alt && !parsed.shift
        if ((options.ignoreEditable ?? plain) && isEditableElement(document.activeElement)) {
            return
        }

        event.preventDefault()
        handler(event)
    }

    onMounted(() => window.addEventListener('keydown', listener))
    onBeforeUnmount(() => window.removeEventListener('keydown', listener))
}

/**
 * The list that owns the arrow/Enter navigation — the last one mounted or
 * hovered, so nested lists
 * never fight over the keys.
 */
export const activeListId = ref<string | null>(null)

export interface ListKeyboardOptions {
    listId: Ref<string> | string
    rowCount: Ref<number> | (() => number)
    /** Enter on the highlighted row. */
    onEnter: (position: number) => void
}

/**
 * Keyboard navigation of a list: ↑/↓ move the highlighted row, Enter opens
 * it. Quiet behind an open modal, while another list owns the keys and while
 * the reader types into a field.
 */
export function useListKeyboard(options: ListKeyboardOptions) {
    const selectedRow = ref(0)
    const topLayer = useTopLayer()

    const id = (): string => unref(options.listId)
    const count = (): number => (typeof options.rowCount === 'function' ? options.rowCount() : options.rowCount.value)

    function claim(): void {
        activeListId.value = id()
    }

    function canHandle(): boolean {
        return activeListId.value === id() && topLayer() && !isEditableElement(document.activeElement)
    }

    function onKeydown(event: KeyboardEvent): void {
        if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
            if (!canHandle()) {
                return
            }
            event.preventDefault()
            selectedRow.value = clampRow(selectedRow.value, event.key === 'ArrowDown' ? 1 : -1, count())

            return
        }

        if (event.key === 'Enter') {
            if (!canHandle() || count() === 0) {
                return
            }
            event.preventDefault()
            options.onEnter(selectedRow.value)
        }
    }

    onMounted(() => {
        claim()
        window.addEventListener('keydown', onKeydown)
    })
    onBeforeUnmount(() => {
        window.removeEventListener('keydown', onKeydown)
        if (activeListId.value === id()) {
            activeListId.value = null
        }
    })

    return { selectedRow, claim, onKeydown }
}
