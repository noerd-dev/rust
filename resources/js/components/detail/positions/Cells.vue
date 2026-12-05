<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../../../composables/useScreen'
import FormControl from '../FormControl.vue'
import Cell from './Cell.vue'
import { usePositionTheme, type PositionCell, type PositionTheme } from './types'

/**
 * The configurable cells of a position row, bound to
 * `row.{field}` of the row screen (NoerdPositionRow). An editable column is a
 * theme control that writes on change and calls the column's `change` method;
 * a readonly scalar a disabled control; an array value plain text. The
 * trailing action cell stays in the row view.
 *
 * Cells and theme default to the row screen's presentNoerdPositionRow() data.
 */
const props = withDefaults(defineProps<{ cells?: PositionCell[] | null; theme?: Partial<PositionTheme> | null }>(), { cells: null, theme: null })

const screen = useScreen()

const resolvedCells = computed<PositionCell[]>(() => props.cells ?? screen.props.value.positionCells ?? [])
const hostTheme = usePositionTheme(() => props.theme ?? screen.props.value.positionTheme)
const resolvedTheme = computed(() => hostTheme())

function value(field: string): unknown {
    return screen.state.row?.[field] ?? null
}

async function update(cell: PositionCell, next: unknown): Promise<void> {
    await screen.set(`row.${cell.field}`, next)
}

function changed(cell: PositionCell): void {
    if (cell.editable && cell.change) {
        void screen.call(cell.change)
    }
}
</script>

<template>
    <Cell v-for="cell in resolvedCells" :key="`position-cell-${cell.field}`" :theme="resolvedTheme" :width="cell.width">
        <span v-if="cell.isArray" class="flex items-center truncate text-sm text-zinc-700" :class="resolvedTheme.textHeight" :title="cell.display ?? ''">
            {{ cell.display }}
        </span>
        <FormControl
            v-else-if="cell.type === 'select'"
            type="select"
            :control-classes="resolvedTheme.controlClasses"
            :model-value="value(cell.field) ?? ''"
            :disabled="!cell.editable"
            @update:model-value="update(cell, $event)"
            @change="changed(cell)"
        >
            <option value="">{{ cell.placeholder }}</option>
            <option v-for="option in cell.options" :key="String(option.value)" :value="option.value">{{ option.label }}</option>
        </FormControl>
        <FormControl
            v-else
            :type="cell.type"
            :control-classes="resolvedTheme.controlClasses"
            :text-height="resolvedTheme.textHeight"
            :model-value="value(cell.field)"
            :step="cell.step ?? undefined"
            :disabled="!cell.editable"
            @update:model-value="update(cell, $event)"
            @change="changed(cell)"
        />
    </Cell>
</template>
