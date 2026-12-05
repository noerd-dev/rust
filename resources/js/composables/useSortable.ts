import { onBeforeUnmount, watch, type Ref } from 'vue'
import Sortable from 'sortablejs'

/**
 * Drag-and-drop
 * reordering of the direct children of `container`. Each child carries its
 * key in `data-sort-item`.
 *
 * Sortable moves the DOM node itself; Vue owns those nodes, so the move is
 * undone right away and `onSort` reports key and new position — the server
 * answers with the reordered list and Vue renders it.
 *
 * `options` are handed to Sortable (e.g. `handle` to drag by a grip only).
 */
export function useSortable(container: Ref<HTMLElement | null>, onSort: (item: string, position: number) => void, options: Sortable.Options = {}): void {
    let instance: Sortable | null = null

    function destroy(): void {
        instance?.destroy()
        instance = null
    }

    watch(
        container,
        (element) => {
            destroy()
            if (!element) {
                return
            }

            instance = Sortable.create(element, {
                animation: 150,
                ...options,
                onEnd: (event) => {
                    const { item, from, oldIndex, newIndex } = event
                    if (oldIndex === undefined || newIndex === undefined || oldIndex === newIndex) {
                        return
                    }

                    // Put the node back where Vue rendered it.
                    from.removeChild(item)
                    from.insertBefore(item, from.children[oldIndex] ?? null)

                    onSort(item.dataset.sortItem ?? '', newIndex)
                },
            })
        },
        { immediate: true, flush: 'post' },
    )

    onBeforeUnmount(destroy)
}
