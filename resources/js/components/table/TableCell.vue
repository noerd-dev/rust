<script setup lang="ts">
import { computed } from 'vue'
import Badge from '../ui/Badge.vue'
import Button from '../ui/Button.vue'
import Icon from '../ui/Icon.vue'
import ListPreview from '../list/ListPreview.vue'
import RowActionMenu from './RowActionMenu.vue'
import { cellRenderer, useListContext } from '../list/context'
import type { ListCell, ListColumn } from '../list/types'
import { __ } from '../../runtime/i18n'

/**
 * One cell of a table list (table/table-cell). The display data comes formatted
 * from the server (ListCellFormatter); a click calls the column's `action:`
 * (default openListRow) with the row id — `.stop` keeps the row click from
 * firing a second time.
 */
const props = defineProps<{
    cell: ListCell
    column: ListColumn
    rowId: string
    /** `{listId}-{column}-{row}`: unique across every list on the page. */
    cellId: string
}>()

const { screen, run, callRow } = useListContext()

const renderer = computed(() => cellRenderer(props.cell.renderer))

function click(): void {
    callRow(props.cell.action, props.rowId)
}

function clickColored(): void {
    if (props.cell.click) {
        void screen.call(props.cell.click.method, props.cell.click.param)

        return
    }
    click()
}

function confirmAndClick(): void {
    if (window.confirm(__('Are you sure you want to delete this entry?'))) {
        click()
    }
}

const checkboxValue = computed({
    get: () => Boolean(props.cell.model ? screen.get(props.cell.model) : false),
    set: (value: boolean) => {
        if (props.cell.model) {
            void screen.set(props.cell.model, value, { live: !!props.cell.live })
        }
    },
})
</script>

<template>
    <td :class="['border-r border-b border-gray-300 py-1 first:pl-4 last:border-r-0', column.translatable ? 'bg-sky-50 group-hover:bg-transparent' : '']">
        <div v-if="cell.kind === 'rowActions'" class="mr-1 ml-auto flex">
            <RowActionMenu v-if="cell.actions" :actions="cell.actions" :row-id="rowId" />
            <!-- Purely decorative row affordance: the row itself is clickable. -->
            <span
                v-else
                aria-hidden="true"
                class="my-auto mr-1 ml-auto flex h-6 items-center justify-center rounded-lg bg-white px-1.5 text-center text-sm opacity-0 shadow-sm group-hover:opacity-100"
            >
                <span class="m-auto">
                    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor" class="h-3! w-3!">
                        <path
                            d="M21.731 2.269a2.625 2.625 0 0 0-3.712 0l-1.157 1.157 3.712 3.712 1.157-1.157a2.625 2.625 0 0 0 0-3.712ZM19.513 8.199l-3.712-3.712-12.15 12.15a5.25 5.25 0 0 0-1.32 2.214l-.8 2.685a.75.75 0 0 0 .933.933l2.685-.8a5.25 5.25 0 0 0 2.214-1.32L19.513 8.2Z"
                        />
                    </svg>
                </span>
            </span>
        </div>

        <div v-else-if="cell.kind === 'selectAction'" class="m-0.5 flex" @click.stop>
            <Button type="button" icon="plus-circle" class="ml-auto" @click.stop.prevent="click">{{ cell.label }}</Button>
        </div>

        <div v-else-if="cell.kind === 'deleteAction'" class="m-0.5 flex">
            <Button variant="danger" class="ml-auto" @click.stop.prevent="confirmAndClick">{{ cell.label }}</Button>
        </div>

        <div v-else-if="cell.kind === 'secondAction'" class="m-0.5 flex">
            <Button variant="secondary" class="ml-auto" @click.stop.prevent="click">{{ cell.label }}</Button>
        </div>

        <!-- A registered `cell:` renderer draws the content; row click, alignment and padding stay the core's. -->
        <div
            v-else-if="renderer && cell.renderer"
            :class="[
                'flex cursor-pointer items-center px-1.5 py-0.5',
                { 'justify-end': column.align === 'right', 'justify-center': column.align === 'center' },
            ]"
            @click.stop.prevent="click"
        >
            <component :is="renderer" :value="cell.renderer.value" :text="cell.renderer.text" :row="cell.renderer.row" :column="cell.renderer.column" />
        </div>

        <template v-else-if="cell.kind === 'bool'">
            <div class="shrink-0 px-3 text-right">
                <svg v-if="cell.truthy" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="h-6 w-6 text-green-400">
                    <path stroke-linecap="round" stroke-linejoin="round" d="M9 12.75 11.25 15 15 9.75M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Z" />
                </svg>
                <svg v-else xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="h-6 w-6 text-red-400">
                    <path stroke-linecap="round" stroke-linejoin="round" d="M9.75 9.75l4.5 4.5m0-4.5-4.5 4.5M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Z" />
                </svg>
            </div>
        </template>

        <template v-else-if="cell.kind === 'boolCheck'">
            <div v-if="cell.truthy" class="shrink-0 px-3 text-right">
                <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="h-6 w-6 text-green-400">
                    <path stroke-linecap="round" stroke-linejoin="round" d="M9 12.75 11.25 15 15 9.75M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Z" />
                </svg>
            </div>
        </template>

        <!-- Rendered as text, not as <input type="date">: the browser would localise a date input by ITS locale. -->
        <template v-else-if="cell.kind === 'date'">
            <span v-if="cell.text" :id="`cell-${cellId}`" class="cursor-pointer px-1.5 py-0.5 text-sm" @click.stop.prevent="click">{{ cell.text }}</span>
        </template>

        <template v-else-if="cell.kind === 'datetime'">
            <span v-if="cell.text" class="cursor-pointer px-1.5 py-0.5 text-sm" @click.stop.prevent="click">{{ cell.text }}</span>
        </template>

        <input
            v-else-if="cell.kind === 'number'"
            :id="`cell-${cellId}`"
            type="text"
            readonly
            class="cursor-pointer border-transparent! ring-0! border-1! focus:ring-0! focus:border-1! active:border-1! p-0 bg-transparent w-full text-sm py-0.5 px-1.5 text-right"
            :value="cell.text"
            @click.stop.prevent="click"
        />

        <input
            v-else-if="cell.kind === 'currency'"
            :id="`cell-${cellId}`"
            type="text"
            readonly
            class="w-full cursor-pointer border-1! border-transparent! bg-transparent p-0 px-1.5 py-0.5 text-right text-sm ring-0! focus:border-1! focus:ring-0! active:border-1!"
            :value="cell.text"
            @click.stop.prevent="click"
        />

        <div v-else-if="cell.kind === 'badge' || cell.kind === 'relationBadge'" class="flex cursor-pointer items-center px-1.5" @click.stop.prevent="click">
            <Badge v-if="cell.text !== ''">{{ cell.text }}</Badge>
        </div>

        <div v-else-if="cell.kind === 'customAttribute'" class="flex cursor-pointer items-center" @click.stop.prevent="click">
            <span class="w-full px-1.5 py-0.5 text-sm">{{ cell.text }}</span>
        </div>

        <!-- Editable checkbox bound to a screen property (`wireModel`.{id}[.`wireModelField`]); a row without the field opts out. -->
        <template v-else-if="cell.kind === 'checkbox'">
            <div v-if="cell.applicable" class="flex items-center justify-center px-1.5" @click.stop>
                <input v-model="checkboxValue" type="checkbox" class="text-brand-primary focus:ring-brand-border h-4 w-4 cursor-pointer rounded border-gray-300" />
            </div>
        </template>

        <div v-else-if="cell.kind === 'badgeWithText' && cell.badgeWithText" class="flex cursor-pointer items-center gap-2 px-1.5 py-0.5" @click.stop.prevent="click">
            <Badge v-if="cell.badgeWithText.badge !== ''" :variant="cell.badgeWithText.variant">{{ cell.badgeWithText.badge }}</Badge>
            <span v-if="cell.badgeWithText.text !== ''" class="text-sm text-gray-600">{{ cell.badgeWithText.text }}</span>
        </div>

        <template v-else-if="cell.kind === 'relationLink'">
            <button
                v-if="cell.text && cell.target"
                :title="cell.text"
                class="ml-1.5 inline-flex max-w-[calc(100%-0.75rem)] min-w-0 cursor-pointer items-center rounded bg-brand-primary/10 px-2 py-1 text-xs font-medium text-brand-primary transition-colors hover:bg-brand-primary/20"
                @click.stop="run(cell.target)"
            >
                <span class="truncate">{{ cell.text }}</span>
            </button>
            <span v-else-if="cell.text" class="block truncate px-1.5 py-0.5 text-sm" :title="cell.text">{{ cell.text }}</span>
        </template>

        <template v-else-if="cell.kind === 'preview'">
            <div v-if="cell.preview" class="px-1.5 py-0.5">
                <ListPreview :preview="cell.preview" size="cell" />
            </div>
        </template>

        <div v-else-if="cell.kind === 'coloredText' && cell.coloredText" class="inline-flex max-w-full min-w-0 cursor-pointer items-center gap-1.5 px-1.5 py-0.5" @click.stop.prevent="clickColored">
            <span v-if="cell.coloredText.prefix !== ''" :class="['shrink-0 text-sm', cell.coloredText.prefixClass]">{{ cell.coloredText.prefix }}</span>
            <span
                v-if="cell.coloredText.text !== ''"
                :title="cell.coloredText.text"
                :class="['truncate text-sm', { 'rounded px-2 font-medium': cell.coloredText.styled }, cell.coloredText.class]"
            >
                {{ cell.coloredText.text }}
            </span>
            <Icon v-if="cell.coloredText.icon" :name="cell.coloredText.icon" :class="['h-4 w-4 shrink-0', cell.coloredText.iconClass]" />
        </div>

        <input
            v-else
            :id="`cell-${cellId}`"
            :type="cell.inputType ?? 'text'"
            readonly
            :title="column.translatable ? __('This field is translatable. The value belongs to the language selected in the language switcher.') : undefined"
            class="w-full cursor-pointer border-1! border-transparent! bg-transparent p-0 px-1.5 py-0.5 text-sm ring-0! focus:border-1! focus:ring-0! active:border-1!"
            :value="cell.text"
            @click.stop.prevent="click"
        />
    </td>
</template>
