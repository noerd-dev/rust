import { onBeforeUnmount, onMounted, type Ref } from 'vue'

/**
 * Call the handler for a pointer press outside
 * the element (and outside any of the extra elements, e.g. a teleported panel).
 */
export function onClickOutside(target: Ref<HTMLElement | null | undefined>, handler: (event: MouseEvent) => void, extra: Array<Ref<HTMLElement | null | undefined>> = []): void {
    const listener = (event: MouseEvent): void => {
        const element = target.value
        const node = event.target as Node | null

        if (!element || !node || element.contains(node)) {
            return
        }
        if (extra.some((ref) => ref.value?.contains(node))) {
            return
        }
        // A target that left the DOM during the click (a re-rendered entry) was inside.
        if (!node.isConnected) {
            return
        }

        handler(event)
    }

    onMounted(() => document.addEventListener('click', listener, true))
    onBeforeUnmount(() => document.removeEventListener('click', listener, true))
}
