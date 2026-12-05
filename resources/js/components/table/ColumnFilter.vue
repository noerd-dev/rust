<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { FunnelIcon as FunnelOutlineIcon } from '@heroicons/vue/24/outline'
import { FunnelIcon as FunnelSolidIcon } from '@heroicons/vue/24/solid'
import { onClickOutside } from '../../composables/onClickOutside'
import { useListContext } from '../list/context'
import type { ColumnFilterData } from '../list/types'
import { __ } from '../../runtime/i18n'

/**
 * Excel-style column filter (table/column-filter): a funnel button opening a
 * popover. In a table header the funnel is revealed on hover; with
 * `filterLabel` (grid lists) the trigger is a standalone labeled chip.
 */
const props = withDefaults(
    defineProps<{
        field: string
        filter: ColumnFilterData
        align?: string
        filterLabel?: string | null
    }>(),
    { align: 'left', filterLabel: null },
)

const { screen } = useListContext()

const open = ref(false)
const value = ref(props.filter.emptiness === null ? props.filter.value : '')
const root = ref<HTMLElement | null>(null)
const trigger = ref<HTMLElement | null>(null)
const panel = ref<HTMLElement | null>(null)
const input = ref<HTMLInputElement | null>(null)
const panelStyle = ref<Record<string, string>>({})

onClickOutside(root, () => (open.value = false), [panel])

// A changed filter (applied, cleared through a chip) restarts the popover state.
watch(
    () => props.filter.value,
    () => {
        value.value = props.filter.emptiness === null ? props.filter.value : ''
    },
)

function place(): void {
    const rect = trigger.value?.getBoundingClientRect()
    if (!rect) {
        return
    }
    const width = panel.value?.offsetWidth || 224
    panelStyle.value = {
        position: 'fixed',
        top: `${rect.bottom}px`,
        left: `${Math.max(4, rect.right - width)}px`,
    }
}

watch(open, async (isOpen) => {
    if (!isOpen) {
        return
    }
    await nextTick()
    place()
    input.value?.focus()
})

function onViewportChange(): void {
    if (open.value) {
        place()
    }
}
window.addEventListener('resize', onViewportChange)
window.addEventListener('scroll', onViewportChange, true)
onBeforeUnmount(() => {
    window.removeEventListener('resize', onViewportChange)
    window.removeEventListener('scroll', onViewportChange, true)
})

function apply(expression: string): void {
    void screen.call('setColumnFilter', props.field, expression)
    open.value = false
}

function clear(): void {
    value.value = ''
    void screen.call('clearColumnFilter', props.field)
    open.value = false
}

const triggerClasses = computed(() => {
    const labeled = props.filterLabel !== null
    const active = props.filter.active

    return {
        'inline-flex items-center gap-1 rounded-md border px-2 py-1 text-sm': labeled,
        'border-brand-primary text-brand-primary': labeled && active,
        'border-gray-300 text-gray-600 hover:border-gray-400 hover:text-gray-900': labeled && !active,
        'flex items-center rounded p-0.5': !labeled,
        'text-brand-primary': !labeled && active,
        'text-gray-400 opacity-0 group-hover/th:opacity-100 focus:opacity-100 hover:text-gray-600': !labeled && !active,
    }
})

const optionClass = (selected: boolean): string =>
    `block w-full rounded px-3 py-1.5 text-left text-sm ${selected ? 'bg-gray-100 font-medium' : 'text-gray-700 hover:bg-gray-50'}`
</script>

<template>
    <div ref="root" :class="['relative', filterLabel === null ? (align === 'right' ? 'ml-1' : 'ml-auto') : '']">
        <button ref="trigger" type="button" :title="__('Filter')" :class="[triggerClasses, open && 'opacity-100']" @click="open = !open">
            <FunnelSolidIcon v-if="filter.active" class="size-3.5" />
            <FunnelOutlineIcon v-else class="size-3.5" />
            <span v-if="filterLabel !== null">{{ filterLabel }}</span>
        </button>

        <!-- Teleported: the sticky header cell carries backdrop-filter, which would
             turn into the containing block of a fixed panel. -->
        <Teleport to="body">
        <Transition
            enter-active-class="transition ease-out duration-150"
            enter-from-class="opacity-0 scale-95"
            enter-to-class="opacity-100 scale-100"
            leave-active-class="transition ease-in duration-75"
            leave-from-class="opacity-100 scale-100"
            leave-to-class="opacity-0 scale-95"
        >
            <div
                v-show="open"
                ref="panel"
                :style="panelStyle"
                class="z-90 w-56 rounded-md bg-white p-2 text-left font-normal whitespace-normal shadow-lg ring-1 ring-black/5 focus:outline-hidden"
                @click.stop
                @keydown.escape.stop="open = false"
            >
                <template v-if="filter.kind === 'bool'">
                    <button
                        v-for="[optionValue, optionLabel] in [
                            ['', __('All')],
                            ['1', __('Yes')],
                            ['0', __('No')],
                        ]"
                        :key="optionValue"
                        type="button"
                        :class="optionClass(filter.value === optionValue)"
                        @click="apply(optionValue)"
                    >
                        {{ optionLabel }}
                    </button>
                </template>

                <div v-else-if="filter.kind === 'options'" class="max-h-64 overflow-y-auto">
                    <button type="button" :class="optionClass(filter.value === '')" @click="apply('')">{{ __('All') }}</button>
                    <button type="button" :class="optionClass(filter.emptiness === true)" @click="apply('=')">{{ __('(Empty)') }}</button>
                    <button type="button" :class="optionClass(filter.emptiness === false)" @click="apply('!=')">{{ __('(Not empty)') }}</button>
                    <button v-for="option in filter.options" :key="option.value" type="button" :class="optionClass(filter.value === option.value)" @click="apply(option.value)">
                        {{ option.label }}
                    </button>
                </div>

                <div v-else class="p-1">
                    <div class="mb-2 flex gap-1">
                        <button
                            v-for="[expression, state, label] in [
                                ['=', true, __('Empty')],
                                ['!=', false, __('Not empty')],
                            ] as Array<[string, boolean, string]>"
                            :key="expression"
                            type="button"
                            :class="[
                                'flex-1 rounded-md border px-2 py-1 text-xs',
                                filter.emptiness === state ? 'border-brand-primary bg-gray-100 font-medium text-brand-primary' : 'border-zinc-300 text-gray-700 hover:bg-gray-50',
                            ]"
                            @click="
                                value = '';
                                apply(expression)
                            "
                        >
                            {{ label }}
                        </button>
                    </div>
                    <input
                        ref="input"
                        v-model="value"
                        type="text"
                        :placeholder="filter.placeholder"
                        class="focus:ring-brand-border w-full rounded-md border border-zinc-300 px-2 py-1.5 text-sm focus:ring-2 focus:outline-none"
                        @keydown.enter.prevent="apply(value)"
                    />
                    <div class="mt-2 flex items-center justify-end gap-2">
                        <button v-if="filter.active" type="button" class="rounded-md px-3 py-1 text-sm text-gray-600 hover:bg-gray-100" @click="clear">
                            {{ __('Clear filter') }}
                        </button>
                        <button type="button" class="bg-brand-primary rounded-md px-3 py-1 text-sm text-brand-primary-text hover:opacity-90" @click="apply(value)">
                            {{ __('Apply') }}
                        </button>
                    </div>
                </div>
            </div>
        </Transition>
        </Teleport>
    </div>
</template>
