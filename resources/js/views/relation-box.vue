<script setup lang="ts">
import { useScreen } from '../composables/useScreen'
import { useModal } from '../composables/useModal'
import { __ } from '../runtime/i18n'
import Icon from '../components/ui/Icon.vue'

/**
 * noerd::relation-box: the tiles of a page's relations, each with the count
 * of related records. A tile opens the related list NARROWED by the current
 * record, so a route only resolves the component — the URL stays put.
 */
interface Tile {
    label: string
    heroicon: string
    modalRoute: string | null
    modalComponent: string | null
    arguments: Record<string, unknown> | unknown[]
    count: number
}

const screen = useScreen()
const { modal, modalRoute } = useModal()

function open(tile: Tile): void {
    const args = tile.arguments && !Array.isArray(tile.arguments) ? tile.arguments : {}

    if (tile.modalRoute) {
        modalRoute(tile.modalRoute, args, { fallbackComponent: tile.modalComponent, rewriteUrl: false })
    } else if (tile.modalComponent) {
        modal(tile.modalComponent, args)
    }
}
</script>

<template>
    <div class="grid grid-cols-6 gap-4 pb-6">
        <button
            v-for="(relation, index) in screen.state.resolvedRelations as Tile[]"
            :key="`relation-${index}`"
            type="button"
            class="flex w-full cursor-pointer items-center gap-2 rounded-lg border border-gray-300 bg-white px-3 py-2 text-left hover:bg-gray-50"
            @click="open(relation)"
        >
            <Icon :name="relation.heroicon" class="h-5 w-5 shrink-0 text-gray-800" />
            <span class="truncate text-sm text-gray-600">{{ __(relation.label) }} ({{ relation.count }})</span>
        </button>
    </div>
</template>
