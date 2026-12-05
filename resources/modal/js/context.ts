import { inject, type ComputedRef, type InjectionKey } from 'vue'

/**
 * What a modal's content may know about the panel around it.
 */
export interface ModalContext {
    isModal: boolean
    isRight: boolean
    modalControlsClass: string
    modalTitleId: string
    modalFullscreen: ComputedRef<boolean>
    modalKey: string
}

export const MODAL_CONTEXT: InjectionKey<ModalContext> = Symbol('noerd.modal')

export function useModalContext(): ModalContext | null {
    return inject(MODAL_CONTEXT, null)
}
