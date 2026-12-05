<script setup lang="ts">
import { computed } from 'vue'
import Badge from '../ui/Badge.vue'
import CellRenderer from './CellRenderer.vue'
import ListPreview from './ListPreview.vue'
import ObjectAccessDenied from './ObjectAccessDenied.vue'
import { useListContext } from './context'
import { useModal } from '../../composables/useModal'
import { __ } from '../../runtime/i18n'

/**
 * The slim widget list (list/minimal): restricted columns, a row click opens
 * the record by its position (findListAction), "Show more" opens the full
 * list narrowed by showMoreArguments — the component behind the route, the
 * browser URL stays.
 */
const { screen, list } = useListContext()
const { modal, modalRoute } = useModal()

const minimal = computed(() => list.value.minimal ?? { columns: [], rows: [], showMore: null })

// Tailwind cannot generate class names at runtime — the YAML `align` maps to literal classes.
const alignClass = (align: string): string => ({ left: 'text-left', center: 'text-center', right: 'text-right' })[align] ?? 'text-left'

function showMore(): void {
    const target = minimal.value.showMore
    if (!target) {
        return
    }
    const args = target.arguments && !Array.isArray(target.arguments) ? { ...target.arguments } : {}

    if (target.route) {
        modalRoute(target.route, args, { rewriteUrl: false, fallbackComponent: target.component })
    } else if (target.component) {
        modal(target.component, args)
    }
}
</script>

<template>
    <!-- Break out of the embedding page's p-6 so the table sits flush to the card edges -->
    <div class="-mx-6">
        <ObjectAccessDenied v-if="list.objectAccessDenied" />
        <template v-else>
            <table class="min-w-full border-separate border-spacing-0">
                <thead>
                    <tr>
                        <th
                            v-for="(column, index) in minimal.columns"
                            :key="index"
                            scope="col"
                            :class="[
                                alignClass(column.align),
                                'border-b border-gray-300 bg-brand-navi/75 py-1 px-2 first:pl-4 last:pr-4 text-[11px] font-medium whitespace-nowrap text-gray-600',
                            ]"
                        >
                            {{ column.label }}
                        </th>
                    </tr>
                </thead>
                <tbody>
                    <tr
                        v-for="row in minimal.rows"
                        :key="`minimal-${list.listId}-${row.position}`"
                        class="hover:bg-brand-bg cursor-pointer"
                        @click="screen.call('findListAction', String(row.position))"
                    >
                        <td
                            v-for="(cell, index) in row.cells"
                            :key="index"
                            :class="[
                                alignClass(minimal.columns[index]?.align ?? 'left'),
                                'border-b border-gray-100 py-1 px-2 first:pl-4 last:pr-4 text-xs whitespace-nowrap text-gray-700',
                            ]"
                        >
                            <CellRenderer v-if="cell.renderer" :renderer="cell.renderer" />
                            <template v-else-if="cell.preview !== undefined">
                                <ListPreview v-if="cell.preview" :preview="cell.preview" size="cell" />
                            </template>
                            <template v-else-if="cell.isBadge">
                                <Badge v-if="cell.text !== ''" size="xs">{{ cell.text }}</Badge>
                            </template>
                            <template v-else>{{ cell.text }}</template>
                        </td>
                    </tr>
                    <tr v-if="minimal.rows.length === 0">
                        <td :colspan="Math.max(minimal.columns.length, 1)" class="border-b border-gray-100 px-4 py-4 text-center">
                            <p class="text-xs text-gray-500">{{ __('No entries yet') }}</p>
                        </td>
                    </tr>
                </tbody>
            </table>

            <div v-if="minimal.showMore" class="border-t border-gray-200 px-4 py-1.5">
                <button type="button" class="text-brand-primary text-xs font-medium hover:underline" @click="showMore">
                    {{ __('Show more') }}
                </button>
            </div>
        </template>
    </div>
</template>
