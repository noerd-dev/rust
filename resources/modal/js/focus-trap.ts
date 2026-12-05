/**
 * A minimal focus trap for the modal panels, so the package needs no npm
 * dependency besides Vue.
 *
 * While a trap is active, Tab and Shift+Tab cycle through the focusable
 * elements of its container, and focus that moves outside (a click on the
 * page, a script) is pulled back to the last element focused inside. Traps
 * form a stack: only the most recently activated trap acts, and only while it
 * is not paused — the panels below the top modal pause theirs. A trap that is
 * deactivated hands the focus back to the element that had it on activation
 * (the button that opened the modal).
 */
export interface FocusTrap {
    activate(): void
    deactivate(): void
    pause(): void
    unpause(): void
}

const FOCUSABLE = [
    'a[href]',
    'area[href]',
    'button:not([disabled])',
    'input:not([disabled]):not([type="hidden"])',
    'select:not([disabled])',
    'textarea:not([disabled])',
    'iframe',
    'audio[controls]',
    'video[controls]',
    '[contenteditable]:not([contenteditable="false"])',
    '[tabindex]',
].join(',')

interface TrapState {
    container: HTMLElement
    paused: boolean
    lastFocused: HTMLElement | null
    /** The element focused when the trap was activated. */
    returnTo: HTMLElement | null
}

const stack: TrapState[] = []

function isVisible(element: HTMLElement): boolean {
    // checkVisibility() is missing in older browsers and in jsdom: treat the element as visible there.
    return typeof element.checkVisibility === 'function' ? element.checkVisibility() : true
}

/** The elements Tab reaches inside the container, in DOM order. */
export function focusableElements(container: HTMLElement): HTMLElement[] {
    return Array.from(container.querySelectorAll<HTMLElement>(FOCUSABLE)).filter(
        (element) => element.tabIndex >= 0 && !element.closest('[inert], [hidden]') && isVisible(element),
    )
}

function currentTrap(): TrapState | null {
    const top = stack[stack.length - 1]

    return top && !top.paused ? top : null
}

function focusInside(trap: TrapState): void {
    const target =
        trap.lastFocused && trap.container.contains(trap.lastFocused)
            ? trap.lastFocused
            : (focusableElements(trap.container)[0] ?? trap.container)

    target.focus()
}

function onKeydown(event: KeyboardEvent): void {
    const trap = currentTrap()

    if (!trap || event.key !== 'Tab') {
        return
    }

    const elements = focusableElements(trap.container)

    if (elements.length === 0) {
        event.preventDefault()
        trap.container.focus()

        return
    }

    const first = elements[0]
    const last = elements[elements.length - 1]
    const active = document.activeElement as HTMLElement | null
    const outside = !active || !trap.container.contains(active)

    if (event.shiftKey && (outside || active === first || active === trap.container)) {
        event.preventDefault()
        last.focus()
    } else if (!event.shiftKey && (outside || active === last)) {
        event.preventDefault()
        first.focus()
    }
}

function onFocusin(event: FocusEvent): void {
    const trap = currentTrap()
    const target = event.target as HTMLElement | null

    if (!trap || !target) {
        return
    }

    if (trap.container.contains(target)) {
        trap.lastFocused = target

        return
    }

    focusInside(trap)
}

function listen(): void {
    document.addEventListener('keydown', onKeydown, true)
    document.addEventListener('focusin', onFocusin, true)
}

function unlisten(): void {
    document.removeEventListener('keydown', onKeydown, true)
    document.removeEventListener('focusin', onFocusin, true)
}

export function createFocusTrap(container: HTMLElement): FocusTrap {
    const state: TrapState = { container, paused: false, lastFocused: null, returnTo: null }

    if (!container.hasAttribute('tabindex')) {
        // The fallback target when the container holds nothing focusable.
        container.setAttribute('tabindex', '-1')
    }

    return {
        activate(): void {
            if (stack.includes(state)) {
                return
            }

            if (stack.length === 0) {
                listen()
            }

            const active = document.activeElement
            state.returnTo = active instanceof HTMLElement && active !== document.body && !container.contains(active) ? active : null

            stack.push(state)
        },
        deactivate(): void {
            const index = stack.indexOf(state)

            if (index === -1) {
                return
            }

            stack.splice(index, 1)

            if (stack.length === 0) {
                unlisten()
            }

            const returnTo = state.returnTo
            state.returnTo = null

            if (returnTo?.isConnected) {
                returnTo.focus({ preventScroll: true })
            }
        },
        pause(): void {
            state.paused = true
        },
        unpause(): void {
            state.paused = false
        },
    }
}

/** Deactivates every trap: test isolation only. */
export function resetFocusTrapsForTests(): void {
    stack.length = 0
    unlisten()
}
