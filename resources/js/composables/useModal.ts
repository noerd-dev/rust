import { modal, modalRoute, type ModalOpenOptions, type ModalRouteOptions } from '../runtime/modal-host'
import { useOptionalScreen } from './useScreen'

/**
 * $modal / $modalRoute: the opener is the surrounding
 * screen, so it refreshes (`refreshList-{name}`) when the modal closes.
 */
export function useModal() {
    const screen = useOptionalScreen()

    return {
        modal: (component: string, args: Record<string, unknown> = {}, options: ModalOpenOptions = {}) =>
            modal(component, args, { source: screen?.name ?? null, ...options }),
        modalRoute: (route: string, args: Record<string, unknown> = {}, options: ModalRouteOptions = {}) =>
            modalRoute(route, args, { source: screen?.name ?? null, ...options }),
    }
}
