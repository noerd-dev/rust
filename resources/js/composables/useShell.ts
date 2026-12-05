import { reactive } from 'vue'

/**
 * The client half of ShellState: sidebar and app bar visibility with a desktop breakpoint that
 * remembers the desktop layout across mobile detours. One shared reactive
 * object, so the layout, the sidebar, the app bar and the top bar (separate
 * screens) read and write the same state.
 */
const DESKTOP_BREAKPOINT = 1024

function viewportIsDesktop(): boolean {
    return typeof window === 'undefined' ? true : window.innerWidth >= DESKTOP_BREAKPOINT
}

export const shell = reactive({
    isDesktop: viewportIsDesktop(),
    showSidebar: true,
    showAppbar: true,
    /** The desktop layout, restored when the viewport grows back to desktop. */
    desktopSidebar: true,
    desktopAppbar: true,
    seeded: false,
})

/**
 * Seed from the session (ShellState) once per page load: on mobile both
 * columns start hidden.
 */
export function seedShell(state: { showSidebar?: boolean; showAppbar?: boolean }): void {
    if (shell.seeded) {
        return
    }

    shell.isDesktop = viewportIsDesktop()
    shell.desktopSidebar = state.showSidebar ?? true
    shell.desktopAppbar = state.showAppbar ?? true
    shell.showSidebar = shell.isDesktop ? shell.desktopSidebar : false
    shell.showAppbar = shell.isDesktop ? shell.desktopAppbar : false
    shell.seeded = true
}

export function handleResize(): void {
    const desktop = viewportIsDesktop()

    if (desktop === shell.isDesktop) {
        return
    }

    shell.isDesktop = desktop

    if (desktop) {
        shell.showSidebar = shell.desktopSidebar
        shell.showAppbar = shell.desktopAppbar
    } else {
        shell.desktopSidebar = shell.showSidebar
        shell.desktopAppbar = shell.showAppbar
        shell.showSidebar = false
        shell.showAppbar = false
    }
}

/**
 * On mobile the navigation is transient: hidden again after every page change.
 */
export function closeMobileNavigation(): void {
    if (!shell.isDesktop) {
        shell.showSidebar = false
        shell.showAppbar = false
    }
}

/** `if (! isDesktop) showSidebar = false` of the navigation entries. */
export function closeSidebarOnMobile(): void {
    if (!shell.isDesktop) {
        shell.showSidebar = false
    }
}

/**
 * The left padding of the main column / left offset of the top bar for the
 * current shell state ('' on mobile).
 */
export function shellOffset(hasNavigation: boolean): string {
    if (!shell.isDesktop) {
        return ''
    }

    if (hasNavigation) {
        if (shell.showSidebar) {
            return shell.showAppbar ? 'var(--sidebar-total-width)' : 'var(--sidebar-nav-width)'
        }

        return shell.showAppbar ? 'var(--sidebar-apps-width)' : ''
    }

    return shell.showAppbar ? 'var(--sidebar-apps-width)' : ''
}

/**
 * Set a CSS custom property on <html> (the banner heights, the navigation
 * width).
 */
export function setRootCssVar(name: string, value: string): void {
    if (typeof document !== 'undefined') {
        document.documentElement.style.setProperty(name, value)
    }
}

export function useShell() {
    return shell
}
