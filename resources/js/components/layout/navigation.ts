import { modal, modalRoute } from '../../runtime/modal-host'
import { closeSidebarOnMobile } from '../../composables/useShell'

/**
 * A navigation entry resolved on the server (SidebarNavigationElement::resolve()).
 */
export interface NavigationEntry {
    title: string
    heroicon: string | null
    external: boolean
    hasTarget: boolean
    isActive: boolean
    href: string | null
    isLink: boolean
    modalRoute: string | null
    modalComponent: string | null
    arguments: Record<string, unknown>
    newRoute: string | null
    newComponent: string | null
    newArguments: Record<string, unknown>
    newSize: 'narrow' | 'default' | null
    key: string
}

export function opensAsModal(entry: NavigationEntry): boolean {
    return !!(entry.modalRoute || entry.modalComponent)
}

/** The modal target of the entry (`$modalRoute(…)` / `$modal(…)`), closing the mobile sidebar. */
export function openEntryModal(entry: NavigationEntry): void {
    if (entry.modalRoute) {
        modalRoute(entry.modalRoute, entry.arguments, { fallbackComponent: entry.modalComponent })
    } else if (entry.modalComponent) {
        modal(entry.modalComponent, entry.arguments)
    }
    closeSidebarOnMobile()
}

/** The "+" create target of the entry. */
export function openNewModal(entry: NavigationEntry): void {
    if (entry.newRoute) {
        modalRoute(entry.newRoute, entry.newArguments, { size: entry.newSize, fallbackComponent: entry.newComponent })
    } else if (entry.newComponent) {
        modal(entry.newComponent, entry.newArguments, { size: entry.newSize })
    }
}
